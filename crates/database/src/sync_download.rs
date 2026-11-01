//! 原子化的数据库同步下载数据结构与 SQLite 批处理原语。
//! 远端记录以 JSON 承载，实体表和列集合仍由本模块的静态映射限定。

use rusqlite::{OptionalExtension, Transaction, params, types::Value};
use serde_json::Value as JsonValue;
use std::sync::LazyLock;

use crate::{Database, SyncEntityKey, SyncEntityType};
use models::sync::{ATTACHMENT_LOCAL_FIELDS, DownloadAction, LocalRecordState};

pub use models::sync::{DownloadApplyOutcome, RemoteRecord};

fn finish_setup(tx: &Transaction<'_>, target: &str) -> rusqlite::Result<()> {
    tx.execute("DELETE FROM sync_conflicts", [])?;
    tx.execute("DELETE FROM sync_meta WHERE key IN ('database_sync_setup_pending','database_sync_library_id','database_sync_remote_fingerprint','database_sync_last_summary')", [])?;
    tx.execute("INSERT INTO sync_meta (key,value) VALUES ('database_sync_target',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [target])?;
    Ok(())
}

impl Database {
    /// Read confirmed baselines for all records, including tombstones.
    pub fn read_local_sync_index(&self) -> rusqlite::Result<Vec<models::sync::LocalSyncEntry>> {
        self.with_transaction(|tx| {
            let mut entries = Vec::new();
            for entity_type in SyncEntityType::ALL {
                let (table, keys, _) = columns(entity_type);
                let fields = keys
                    .iter()
                    .map(|key| format!("`{key}`"))
                    .collect::<Vec<_>>()
                    .join(",");
                let mut statement =
                    tx.prepare(&format!("SELECT {fields},synced_version FROM `{table}`"))?;
                let mut rows = statement.query([])?;
                while let Some(row) = rows.next()? {
                    let key = if keys.len() == 1 {
                        SyncEntityKey::Id(row.get(0)?)
                    } else {
                        SyncEntityKey::Relation {
                            left: row.get(0)?,
                            right: row.get(1)?,
                        }
                    };
                    let synced_version: i64 = row.get(keys.len())?;
                    if synced_version < 0 {
                        return Err(rusqlite::Error::InvalidQuery);
                    }
                    entries.push(models::sync::LocalSyncEntry {
                        entity_type,
                        key,
                        synced_version,
                    });
                }
            }
            Ok(entries)
        })
    }

    /// A complete, consistent local source, including clean rows and tombstones.
    pub fn read_sync_snapshot(&self) -> rusqlite::Result<Vec<RemoteRecord>> {
        self.with_transaction(|tx| {
            let mut records = Vec::new();
            for entity in SyncEntityType::ALL {
                let (table, _, names) = columns(entity);
                let select = names
                    .iter()
                    .map(|n| format!("`{n}`"))
                    .collect::<Vec<_>>()
                    .join(",");
                let mut stmt = tx.prepare(&format!("SELECT {select} FROM `{table}`"))?;
                let mut rows = stmt.query([])?;
                while let Some(row) = rows.next()? {
                    let mut payload = serde_json::Map::new();
                    for (index, name) in names.iter().enumerate() {
                        payload.insert(
                            (*name).to_string(),
                            sqlite_to_json(&row.get::<_, Value>(index)?),
                        );
                    }
                    let version = payload
                        .get("version")
                        .and_then(JsonValue::as_i64)
                        .filter(|v| *v > 0)
                        .ok_or(rusqlite::Error::InvalidQuery)?;
                    records.push(RemoteRecord {
                        entity_type: entity,
                        version,
                        payload: JsonValue::Object(payload),
                    });
                }
            }
            Ok(records)
        })
    }

    /// User-confirmed replacement. No intermediate empty local database is
    /// observable, and invalid data rolls back rows and file state.
    pub fn replace_from_remote(
        &self,
        records: &[RemoteRecord],
        target: &str,
        expected_revision: u64,
    ) -> rusqlite::Result<()> {
        self.with_transaction(|tx| {
            if tx.total_changes() != expected_revision {
                return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
                    std::io::Error::other("本地数据已变化，请重新确认覆盖"),
                )));
            }
            let local_fields = {
                let mut statement = tx.prepare("SELECT id, file_path, etag, hash FROM attachments")?;
                statement.query_map([], |row| Ok((
                    row.get::<_, String>(0)?,
                    [row.get::<_, Value>(1)?, row.get::<_, Value>(2)?, row.get::<_, Value>(3)?],
                )))?.collect::<rusqlite::Result<Vec<_>>>()?
            };
            for entity in SyncEntityType::ALL.iter().rev() {
                tx.execute(&format!("DELETE FROM `{}`", entity.as_str()), [])?;
            }
            apply_remote_records(tx, records)?;
            {
                let mut restore = tx.prepare_cached("UPDATE attachments SET file_path=?1, etag=?2, hash=?3 WHERE id=?4")?;
                for (id, values) in local_fields {
                    restore.execute(params![values[0], values[1], values[2], id])?;
                }
            }
            Self::insert_default_data(tx)?;
            for table in [
                "file_sync_baselines",
                "file_sync_local_cache",
                "file_sync_conflicts",
                "file_sync_downloads",
            ] {
                tx.execute(&format!("DELETE FROM {table} WHERE attachment_id NOT IN (SELECT id FROM attachments)"), [])?;
            }
            tx.execute(
                "DELETE FROM sync_meta WHERE key = 'file_sync_last_summary'",
                [],
            )?;
            finish_setup(tx, target)
        })
    }

    /// Rebase only the exact rows sent to the freshly replaced remote. Local
    /// edits made during upload remain dirty and will be sent incrementally.
    pub fn confirm_remote_replacement(
        &self,
        records: &[RemoteRecord],
        target: &str,
    ) -> rusqlite::Result<()> {
        self.with_transaction(|tx| {
            // Rows created after the snapshot must also start at remote base 0.
            for entity in SyncEntityType::ALL {
                tx.execute(&format!("UPDATE `{}` SET synced_version=0,is_dirty=1", entity.as_str()), [])?;
            }
            for record in records {
                let (table, keys, _) = columns(record.entity_type);
                let key = record.key().ok_or(rusqlite::Error::InvalidQuery)?;
                let mut values = vec![Value::Integer(record.version)];
                values.extend(key_params(&key).into_iter().map(Value::Text));
                let where_sql = keys.iter().enumerate().map(|(i,k)| format!("`{k}`=?{}", i+2)).collect::<Vec<_>>().join(" AND ");
                tx.execute(&format!("UPDATE `{table}` SET synced_version=1,is_dirty=CASE WHEN version=?1 THEN 0 ELSE 1 END WHERE {where_sql}"), rusqlite::params_from_iter(values))?;
            }
            finish_setup(tx, target)
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RemoteRecordValidationError {
    pub entity_type: SyncEntityType,
    pub batch_index: usize,
    pub reason: &'static str,
    pub kind_encoding: Option<&'static str>,
    pub rect_presence: Option<&'static str>,
    pub field: Option<&'static str>,
}

impl std::fmt::Display for RemoteRecordValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "invalid_remote_record entity_type={} batch_index={} reason={}",
            self.entity_type.as_str(),
            self.batch_index,
            self.reason
        )?;
        if let Some(kind) = self.kind_encoding {
            write!(f, " kind_encoding={kind}")?;
        }
        if let Some(rect) = self.rect_presence {
            write!(f, " rect_presence={rect}")?;
        }
        if let Some(field) = self.field {
            write!(f, " field={field}")?;
        }
        Ok(())
    }
}

impl std::error::Error for RemoteRecordValidationError {}

impl From<RemoteRecordValidationError> for rusqlite::Error {
    fn from(err: RemoteRecordValidationError) -> Self {
        rusqlite::Error::ToSqlConversionFailure(Box::new(err))
    }
}

pub(crate) fn normalize_annotation_payload(
    payload: &JsonValue,
    batch_index: usize,
) -> Result<(crate::RemoteAnnotationPayload, JsonValue), RemoteRecordValidationError> {
    let obj = payload.as_object().ok_or(RemoteRecordValidationError {
        entity_type: SyncEntityType::Annotation,
        batch_index,
        reason: "invalid_payload_shape",
        kind_encoding: None,
        rect_presence: None,
        field: None,
    })?;

    let make_err = |reason: &'static str,
                    field: Option<&'static str>,
                    kind_encoding: Option<&'static str>,
                    rect_presence: Option<&'static str>| {
        RemoteRecordValidationError {
            entity_type: SyncEntityType::Annotation,
            batch_index,
            reason,
            kind_encoding,
            rect_presence,
            field,
        }
    };

    let id = match obj.get("id") {
        Some(JsonValue::String(s)) => s.clone(),
        None => return Err(make_err("missing_required_field", Some("id"), None, None)),
        Some(_) => return Err(make_err("invalid_field_type", Some("id"), None, None)),
    };

    let document_id = match obj.get("document_id") {
        Some(JsonValue::String(s)) => s.clone(),
        None => {
            return Err(make_err(
                "missing_required_field",
                Some("document_id"),
                None,
                None,
            ));
        }
        Some(_) => {
            return Err(make_err(
                "invalid_field_type",
                Some("document_id"),
                None,
                None,
            ));
        }
    };

    let page = match obj.get("page") {
        Some(JsonValue::Number(num)) => {
            let n = num
                .as_i64()
                .ok_or_else(|| make_err("invalid_field_type", Some("page"), None, None))?;
            u16::try_from(n)
                .map_err(|_| make_err("invalid_field_type", Some("page"), None, None))?
        }
        None => return Err(make_err("missing_required_field", Some("page"), None, None)),
        Some(_) => return Err(make_err("invalid_field_type", Some("page"), None, None)),
    };

    let is_deleted = match obj.get("is_deleted") {
        Some(JsonValue::Bool(b)) => *b,
        Some(JsonValue::Number(num)) => match num.as_i64() {
            Some(0) => false,
            Some(1) => true,
            _ => {
                return Err(make_err(
                    "invalid_field_type",
                    Some("is_deleted"),
                    None,
                    None,
                ));
            }
        },
        None => {
            return Err(make_err(
                "missing_required_field",
                Some("is_deleted"),
                None,
                None,
            ));
        }
        Some(_) => {
            return Err(make_err(
                "invalid_field_type",
                Some("is_deleted"),
                None,
                None,
            ));
        }
    };

    let version = match obj.get("version") {
        Some(JsonValue::Number(num)) => {
            let n = num
                .as_i64()
                .ok_or_else(|| make_err("invalid_field_type", Some("version"), None, None))?;
            i32::try_from(n)
                .map_err(|_| make_err("invalid_field_type", Some("version"), None, None))?
        }
        None => {
            return Err(make_err(
                "missing_required_field",
                Some("version"),
                None,
                None,
            ));
        }
        Some(_) => return Err(make_err("invalid_field_type", Some("version"), None, None)),
    };

    let created_at = match obj.get("created_at") {
        Some(JsonValue::Number(num)) => num
            .as_i64()
            .ok_or_else(|| make_err("invalid_field_type", Some("created_at"), None, None))?,
        None => {
            return Err(make_err(
                "missing_required_field",
                Some("created_at"),
                None,
                None,
            ));
        }
        Some(_) => {
            return Err(make_err(
                "invalid_field_type",
                Some("created_at"),
                None,
                None,
            ));
        }
    };

    let updated_at = match obj.get("updated_at") {
        Some(JsonValue::Number(num)) => num
            .as_i64()
            .ok_or_else(|| make_err("invalid_field_type", Some("updated_at"), None, None))?,
        None => {
            return Err(make_err(
                "missing_required_field",
                Some("updated_at"),
                None,
                None,
            ));
        }
        Some(_) => {
            return Err(make_err(
                "invalid_field_type",
                Some("updated_at"),
                None,
                None,
            ));
        }
    };

    let color_str = match obj.get("color") {
        Some(JsonValue::String(s)) => s.as_str(),
        None => {
            return Err(make_err(
                "missing_required_field",
                Some("color"),
                None,
                None,
            ));
        }
        Some(_) => return Err(make_err("invalid_field_type", Some("color"), None, None)),
    };

    let color = match color_str {
        "Yellow" | "Red" | "Green" | "Blue" | "Purple" | "Magenta" | "Orange" | "Gray" => {
            color_str.to_string()
        }
        _ => {
            return Err(make_err(
                "unknown_annotation_color",
                Some("color"),
                None,
                None,
            ));
        }
    };

    let range = match obj.get("range") {
        None | Some(JsonValue::Null) => None,
        Some(JsonValue::String(s)) => {
            if serde_json::from_str::<models::TextRange>(s).is_err() {
                return Err(make_err("invalid_range_json", Some("range"), None, None));
            }
            Some(s.clone())
        }
        Some(_) => return Err(make_err("invalid_range_json", Some("range"), None, None)),
    };

    let note = match obj.get("note") {
        None | Some(JsonValue::Null) => None,
        Some(JsonValue::String(s)) => Some(s.clone()),
        Some(_) => return Err(make_err("invalid_field_type", Some("note"), None, None)),
    };

    let parse_coord = |key: &'static str| -> Result<Option<f32>, RemoteRecordValidationError> {
        match obj.get(key) {
            None | Some(JsonValue::Null) => Ok(None),
            Some(JsonValue::Number(num)) => {
                let f = num
                    .as_f64()
                    .ok_or_else(|| make_err("invalid_coordinate_type", Some(key), None, None))?
                    as f32;
                if f.is_nan() || f.is_infinite() {
                    return Err(make_err("invalid_coordinate_type", Some(key), None, None));
                }
                Ok(Some(f))
            }
            _ => Err(make_err("invalid_coordinate_type", Some(key), None, None)),
        }
    };

    let flat_x = parse_coord("rect_x")?;
    let flat_y = parse_coord("rect_y")?;
    let flat_w = parse_coord("rect_w")?;
    let flat_h = parse_coord("rect_h")?;

    let rect_presence = match (flat_x, flat_y, flat_w, flat_h) {
        (Some(_), Some(_), Some(_), Some(_)) => "all_present",
        (None, None, None, None) => "all_null",
        _ => "partial",
    };

    let kind_val = obj.get("kind").ok_or_else(|| {
        make_err(
            "missing_required_field",
            Some("kind"),
            None,
            Some(rect_presence),
        )
    })?;

    let (canonical_kind, out_x, out_y, out_w, out_h) = match kind_val {
        JsonValue::String(s) => match s.as_str() {
            "Highlight" | "Underline" => {
                if rect_presence != "all_null" {
                    return Err(make_err(
                        "non_rectangle_has_coordinates",
                        None,
                        Some("canonical_string"),
                        Some(rect_presence),
                    ));
                }
                (s.clone(), None, None, None, None)
            }
            "Rectangle" => {
                if rect_presence != "all_present" {
                    return Err(make_err(
                        "missing_rectangle_coordinate",
                        None,
                        Some("canonical_string"),
                        Some(rect_presence),
                    ));
                }
                ("Rectangle".to_string(), flat_x, flat_y, flat_w, flat_h)
            }
            other => {
                if let Ok(parsed_json) = serde_json::from_str::<JsonValue>(other) {
                    if let Some(map) = parsed_json.as_object() {
                        decode_legacy_kind_object(
                            map,
                            flat_x,
                            flat_y,
                            flat_w,
                            flat_h,
                            rect_presence,
                            make_err,
                        )?
                    } else if let Some(unquoted) = parsed_json.as_str() {
                        match unquoted {
                            "Highlight" | "Underline" => {
                                if rect_presence != "all_null" {
                                    return Err(make_err(
                                        "non_rectangle_has_coordinates",
                                        None,
                                        Some("canonical_string"),
                                        Some(rect_presence),
                                    ));
                                }
                                (unquoted.to_string(), None, None, None, None)
                            }
                            "Rectangle" => {
                                if rect_presence != "all_present" {
                                    return Err(make_err(
                                        "missing_rectangle_coordinate",
                                        None,
                                        Some("canonical_string"),
                                        Some(rect_presence),
                                    ));
                                }
                                ("Rectangle".to_string(), flat_x, flat_y, flat_w, flat_h)
                            }
                            _ => {
                                return Err(make_err(
                                    "unknown_annotation_kind",
                                    Some("kind"),
                                    Some("unknown"),
                                    Some(rect_presence),
                                ));
                            }
                        }
                    } else {
                        return Err(make_err(
                            "unknown_annotation_kind",
                            Some("kind"),
                            Some("unknown"),
                            Some(rect_presence),
                        ));
                    }
                } else {
                    return Err(make_err(
                        "unknown_annotation_kind",
                        Some("kind"),
                        Some("unknown"),
                        Some(rect_presence),
                    ));
                }
            }
        },
        JsonValue::Object(map) => {
            decode_legacy_kind_object(map, flat_x, flat_y, flat_w, flat_h, rect_presence, make_err)?
        }
        _ => {
            return Err(make_err(
                "unsupported_legacy_annotation_encoding",
                Some("kind"),
                Some("unknown"),
                Some(rect_presence),
            ));
        }
    };

    let payload = crate::RemoteAnnotationPayload {
        id: id.clone(),
        document_id: document_id.clone(),
        page,
        kind: canonical_kind.clone(),
        color: color.clone(),
        range: range.clone(),
        note: note.clone(),
        rect_x: out_x,
        rect_y: out_y,
        rect_w: out_w,
        rect_h: out_h,
        is_deleted,
        version,
        created_at,
        updated_at,
    };

    let mut canonical_json = serde_json::Map::new();
    canonical_json.insert("id".into(), JsonValue::String(id));
    canonical_json.insert("document_id".into(), JsonValue::String(document_id));
    canonical_json.insert("page".into(), JsonValue::from(page));
    canonical_json.insert("kind".into(), JsonValue::String(canonical_kind));
    canonical_json.insert("color".into(), JsonValue::String(color));
    canonical_json.insert(
        "range".into(),
        range.map(JsonValue::String).unwrap_or(JsonValue::Null),
    );
    canonical_json.insert(
        "note".into(),
        note.map(JsonValue::String).unwrap_or(JsonValue::Null),
    );
    canonical_json.insert(
        "rect_x".into(),
        out_x.map(JsonValue::from).unwrap_or(JsonValue::Null),
    );
    canonical_json.insert(
        "rect_y".into(),
        out_y.map(JsonValue::from).unwrap_or(JsonValue::Null),
    );
    canonical_json.insert(
        "rect_w".into(),
        out_w.map(JsonValue::from).unwrap_or(JsonValue::Null),
    );
    canonical_json.insert(
        "rect_h".into(),
        out_h.map(JsonValue::from).unwrap_or(JsonValue::Null),
    );
    canonical_json.insert("is_deleted".into(), JsonValue::Bool(is_deleted));
    canonical_json.insert("version".into(), JsonValue::from(version));
    canonical_json.insert("created_at".into(), JsonValue::from(created_at));
    canonical_json.insert("updated_at".into(), JsonValue::from(updated_at));

    Ok((payload, JsonValue::Object(canonical_json)))
}

type DecodedAnnotationKind = (String, Option<f32>, Option<f32>, Option<f32>, Option<f32>);

fn decode_legacy_kind_object<F>(
    map: &serde_json::Map<String, JsonValue>,
    flat_x: Option<f32>,
    flat_y: Option<f32>,
    flat_w: Option<f32>,
    flat_h: Option<f32>,
    rect_presence: &'static str,
    make_err: F,
) -> Result<DecodedAnnotationKind, RemoteRecordValidationError>
where
    F: Fn(
        &'static str,
        Option<&'static str>,
        Option<&'static str>,
        Option<&'static str>,
    ) -> RemoteRecordValidationError,
{
    if map.len() != 1 {
        return Err(make_err(
            "unsupported_legacy_annotation_encoding",
            Some("kind"),
            Some("legacy_object"),
            Some(rect_presence),
        ));
    }

    if let Some((k, v)) = map.iter().next() {
        match k.as_str() {
            "Highlight" | "Underline" => {
                if rect_presence != "all_null" {
                    return Err(make_err(
                        "non_rectangle_has_coordinates",
                        None,
                        Some("legacy_object"),
                        Some(rect_presence),
                    ));
                }
                Ok((k.clone(), None, None, None, None))
            }
            "Rectangle" => {
                let rect_obj = v.as_object().ok_or_else(|| {
                    make_err(
                        "unsupported_legacy_annotation_encoding",
                        Some("kind"),
                        Some("legacy_object"),
                        Some(rect_presence),
                    )
                })?;
                let parse_nested =
                    |f_name: &'static str| -> Result<f32, RemoteRecordValidationError> {
                        let num = rect_obj
                            .get(f_name)
                            .and_then(JsonValue::as_f64)
                            .ok_or_else(|| {
                                make_err(
                                    "missing_rectangle_coordinate",
                                    Some(f_name),
                                    Some("legacy_object"),
                                    Some(rect_presence),
                                )
                            })? as f32;
                        if num.is_nan() || num.is_infinite() {
                            return Err(make_err(
                                "invalid_coordinate_type",
                                Some(f_name),
                                Some("legacy_object"),
                                Some(rect_presence),
                            ));
                        }
                        Ok(num)
                    };
                let nx = parse_nested("x")?;
                let ny = parse_nested("y")?;
                let nw = parse_nested("w")?;
                let nh = parse_nested("h")?;

                match rect_presence {
                    "all_null" => Ok((
                        "Rectangle".to_string(),
                        Some(nx),
                        Some(ny),
                        Some(nw),
                        Some(nh),
                    )),
                    "all_present" => {
                        let px = flat_x.unwrap();
                        let py = flat_y.unwrap();
                        let pw = flat_w.unwrap();
                        let ph = flat_h.unwrap();
                        let coords_match = (px - nx).abs() < 1e-5
                            && (py - ny).abs() < 1e-5
                            && (pw - nw).abs() < 1e-5
                            && (ph - nh).abs() < 1e-5;
                        if !coords_match {
                            return Err(make_err(
                                "legacy_rectangle_coordinate_mismatch",
                                None,
                                Some("legacy_object"),
                                Some("all_present"),
                            ));
                        }
                        Ok((
                            "Rectangle".to_string(),
                            Some(px),
                            Some(py),
                            Some(pw),
                            Some(ph),
                        ))
                    }
                    _ => Err(make_err(
                        "missing_rectangle_coordinate",
                        None,
                        Some("legacy_object"),
                        Some("partial"),
                    )),
                }
            }
            _ => Err(make_err(
                "unsupported_legacy_annotation_encoding",
                Some("kind"),
                Some("legacy_object"),
                Some(rect_presence),
            )),
        }
    } else {
        Err(make_err(
            "unsupported_legacy_annotation_encoding",
            Some("kind"),
            Some("legacy_object"),
            Some(rect_presence),
        ))
    }
}

/// 在单个事务中应用所有记录；任一记录失败时整体回滚。
/// Used by explicit conflict resolution ("use remote") — unconditional apply.
pub fn apply_remote_records(
    tx: &Transaction<'_>,
    records: &[RemoteRecord],
) -> rusqlite::Result<usize> {
    for (batch_index, record) in records.iter().enumerate() {
        upsert_remote_record(tx, record, batch_index, false)?;
    }
    Ok(records.len())
}

fn canonical_remote_payload(
    record: &RemoteRecord,
    batch_index: usize,
) -> rusqlite::Result<serde_json::Map<String, JsonValue>> {
    let entity = record.entity_type;
    record
        .payload
        .as_object()
        .ok_or(RemoteRecordValidationError {
            entity_type: entity,
            batch_index,
            reason: "invalid_payload_shape",
            kind_encoding: None,
            rect_presence: None,
            field: None,
        })?;
    let canonical_payload = if entity == SyncEntityType::Annotation {
        let (_, canonical_json) = normalize_annotation_payload(&record.payload, batch_index)?;
        canonical_json
    } else {
        record.payload.clone()
    };
    canonical_payload.as_object().cloned().ok_or_else(|| {
        RemoteRecordValidationError {
            entity_type: entity,
            batch_index,
            reason: "invalid_payload_shape",
            kind_encoding: None,
            rect_presence: None,
            field: None,
        }
        .into()
    })
}

/// Shared structural UUID contract for SQLite and MySQL write boundaries.
/// Returns a field name only, never payload contents or credentials.
pub fn invalid_uuid_field(payload: &JsonValue) -> Option<&'static str> {
    for field in [
        "id",
        "literature_id",
        "publication_id",
        "author_id",
        "folder_id",
        "tag_id",
        "feed_id",
        "parent_id",
        "source_id",
        "target_id",
    ] {
        if let Some(value) = payload.get(field).filter(|v| field == "id" || !v.is_null())
            && value
                .as_str()
                .is_none_or(|id| uuid::Uuid::parse_str(id).is_err())
        {
            return Some(field);
        }
    }
    if let Some(value) = payload.get("document_id")
        && value.as_str().is_none_or(|doc| {
            doc.split("::").count() > 2
                || doc
                    .split("::")
                    .any(|part| uuid::Uuid::parse_str(part).is_err())
        })
    {
        return Some("document_id");
    }
    if let Some(value) = payload.get("authors").filter(|v| !v.is_null()) {
        let parsed = if let Some(text) = value.as_str() {
            match serde_json::from_str::<JsonValue>(text) {
                Ok(v) => v,
                Err(_) => return Some("authors"),
            }
        } else {
            value.clone()
        };
        if parsed.as_array().is_none_or(|list| {
            list.iter().any(|a| {
                a.get("id")
                    .and_then(JsonValue::as_str)
                    .is_none_or(|id| uuid::Uuid::parse_str(id).is_err())
            })
        }) {
            return Some("authors");
        }
    }
    None
}

fn validate_remote_columns(
    record: &RemoteRecord,
    batch_index: usize,
    canon_obj: &serde_json::Map<String, JsonValue>,
) -> rusqlite::Result<()> {
    let entity = record.entity_type;
    if let Some(field) = invalid_uuid_field(&JsonValue::Object(canon_obj.clone())) {
        return Err(RemoteRecordValidationError {
            entity_type: entity,
            batch_index,
            reason: "invalid_uuid",
            kind_encoding: None,
            rect_presence: None,
            field: Some(field),
        }
        .into());
    }
    let (_, _, columns) = columns(entity);
    for column in columns {
        if !canon_obj.contains_key(*column) {
            return Err(RemoteRecordValidationError {
                entity_type: entity,
                batch_index,
                reason: "missing_required_field",
                kind_encoding: None,
                rect_presence: None,
                field: Some(*column),
            }
            .into());
        }
    }
    if entity == SyncEntityType::Literature {
        validate_bibtex_value(canon_obj.get("bibtex_data").unwrap_or(&JsonValue::Null)).map_err(
            |reason| RemoteRecordValidationError {
                entity_type: entity,
                batch_index,
                reason,
                kind_encoding: None,
                rect_presence: None,
                field: Some("bibtex_data"),
            },
        )?;
    }
    Ok(())
}

/// Validate both SQLite text and model JSON forms before writing either backend.
pub(crate) fn validate_bibtex_value(value: &JsonValue) -> Result<(), &'static str> {
    if value.is_null() {
        return Ok(());
    }
    let text = match value {
        JsonValue::String(text) => text.clone(),
        JsonValue::Object(_) => value.to_string(),
        _ => return Err("invalid_bibtex_data_shape"),
    };
    if text.len() > 16_777_215 {
        return Err("bibtex_data_exceeds_mysql_mediumtext");
    }
    let data: models::BibtexData =
        serde_json::from_str(&text).map_err(|_| "invalid_bibtex_data")?;
    data.validate()
        .map_err(|_| "unsupported_or_invalid_bibtex_data")
}

/// 两种写入共用字段映射；SQL 只生成一次，预编译语句由 SQLite 连接缓存。
fn upsert_sql(
    entity: SyncEntityType,
    dirty_guard: bool,
    legacy_type: bool,
) -> rusqlite::Result<&'static str> {
    static SQL: LazyLock<Vec<(SyncEntityType, [String; 4])>> = LazyLock::new(|| {
        SyncEntityType::ALL
            .into_iter()
            .map(|entity| {
                let (table, keys, columns) = columns(entity);
                let mut names = columns.to_vec();
                names.extend(["is_dirty", "synced_version"]);
                let fields = names
                    .iter()
                    .map(|name| format!("`{name}`"))
                    .collect::<Vec<_>>()
                    .join(",");
                let placeholders = (1..=names.len())
                    .map(|i| format!("?{i}"))
                    .collect::<Vec<_>>()
                    .join(",");
                let updates = names
                    .iter()
                    .filter(|name| !keys.contains(name)
                        && !(entity == SyncEntityType::Attachment && ATTACHMENT_LOCAL_FIELDS.contains(name)))
                    .map(|name| format!("`{name}` = excluded.`{name}`"))
                    .collect::<Vec<_>>()
                    .join(",");
                let keys = keys
                    .iter()
                    .map(|key| format!("`{key}`"))
                    .collect::<Vec<_>>()
                    .join(",");
                let sql = format!("INSERT INTO `{table}` ({fields}) VALUES ({placeholders}) ON CONFLICT ({keys}) DO UPDATE SET {updates}");
                let guarded = format!("{sql} WHERE `is_dirty` = 0");
                let legacy = if entity == SyncEntityType::Literature {
                    format!("INSERT INTO `{table}` ({fields},`type`) VALUES ({placeholders},'other') ON CONFLICT ({keys}) DO UPDATE SET {updates}")
                } else {
                    sql.clone()
                };
                let legacy_guarded = format!("{legacy} WHERE `is_dirty` = 0");
                (entity, [sql, guarded, legacy, legacy_guarded])
            })
            .collect()
    });
    SQL.iter()
        .find(|(mapped, _)| *mapped == entity)
        .map(|(_, sql)| sql[usize::from(dirty_guard) + 2 * usize::from(legacy_type)].as_str())
        .ok_or(rusqlite::Error::InvalidQuery)
}

fn upsert_remote_record(
    tx: &Transaction<'_>,
    record: &RemoteRecord,
    batch_index: usize,
    dirty_guard: bool,
) -> rusqlite::Result<usize> {
    let mut canon_obj = canonical_remote_payload(record, batch_index)?;
    if record.entity_type == SyncEntityType::Attachment {
        // New rows have no local bytes. Updates deliberately omit these columns.
        canon_obj.insert("file_path".into(), JsonValue::String(String::new()));
        canon_obj.insert("etag".into(), JsonValue::Null);
        canon_obj.insert("hash".into(), JsonValue::Null);
    }
    validate_remote_columns(record, batch_index, &canon_obj)?;
    let (_, _, columns) = columns(record.entity_type);
    let values = columns
        .iter()
        .map(|name| json_value(canon_obj.get(*name)))
        .chain([Value::Integer(0), Value::Integer(record.version)]);
    let legacy_type = record.entity_type == SyncEntityType::Literature
        && tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('literatures') WHERE name='type')",
            [],
            |row| row.get::<_, bool>(0),
        )?;
    tx.prepare_cached(upsert_sql(record.entity_type, dirty_guard, legacy_type)?)?
        .execute(rusqlite::params_from_iter(values))
}

fn key_params(key: &SyncEntityKey) -> Vec<String> {
    match key {
        SyncEntityKey::Id(v) => vec![v.clone()],
        SyncEntityKey::Relation { left, right } => vec![left.clone(), right.clone()],
    }
}

fn key_where(keys: &[&str]) -> String {
    keys.iter()
        .enumerate()
        .map(|(i, k)| format!("`{k}` = ?{}", i + 1))
        .collect::<Vec<_>>()
        .join(" AND ")
}

fn sqlite_to_json(value: &Value) -> JsonValue {
    match value {
        Value::Null => JsonValue::Null,
        Value::Integer(i) => JsonValue::from(*i),
        Value::Real(f) => serde_json::Number::from_f64(*f)
            .map(JsonValue::Number)
            .unwrap_or(JsonValue::Null),
        Value::Text(t) => JsonValue::String(t.clone()),
        Value::Blob(b) => JsonValue::String(format!("<blob:{}>", b.len())),
    }
}

fn local_state_tx(
    tx: &Transaction<'_>,
    entity: SyncEntityType,
    key: &SyncEntityKey,
) -> rusqlite::Result<Option<LocalRecordState>> {
    let (table, keys, _) = columns(entity);
    let params = key_params(key);
    let sql = format!(
        "SELECT is_dirty, synced_version FROM `{table}` WHERE {}",
        key_where(keys)
    );
    let row = tx
        .query_row(&sql, rusqlite::params_from_iter(params.iter()), |r| {
            Ok(LocalRecordState {
                is_dirty: r.get::<_, Option<i64>>(0)?.unwrap_or(0) != 0,
                synced_version: r.get::<_, Option<i64>>(1)?.unwrap_or(0),
            })
        })
        .optional()?;
    Ok(row)
}

pub(crate) fn local_row_json_tx(
    tx: &Transaction<'_>,
    entity: SyncEntityType,
    key: &SyncEntityKey,
) -> rusqlite::Result<Option<String>> {
    let (table, keys, cols) = columns(entity);
    let params = key_params(key);
    let mut select_cols: Vec<&str> = cols.to_vec();
    select_cols.extend(["is_dirty", "synced_version"]);
    let sql = format!(
        "SELECT {} FROM `{table}` WHERE {}",
        select_cols
            .iter()
            .map(|c| format!("`{c}`"))
            .collect::<Vec<_>>()
            .join(","),
        key_where(keys)
    );
    let mut stmt = tx.prepare(&sql)?;
    let mut rows = stmt.query(rusqlite::params_from_iter(params.iter()))?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    let mut map = serde_json::Map::new();
    for (idx, col) in select_cols.iter().enumerate() {
        let value: Value = row.get(idx)?;
        let json = if *col == "is_dirty" {
            match &value {
                Value::Integer(i) => JsonValue::Bool(*i != 0),
                Value::Text(t) => JsonValue::Bool(t == "1" || t.eq_ignore_ascii_case("true")),
                other => sqlite_to_json(other),
            }
        } else {
            sqlite_to_json(&value)
        };
        map.insert((*col).to_string(), json);
    }
    Ok(Some(JsonValue::Object(map).to_string()))
}

fn insert_download_conflict_tx(
    tx: &Transaction<'_>,
    record: &RemoteRecord,
    key: &SyncEntityKey,
    local_record: String,
) -> rusqlite::Result<()> {
    let entity_id = crate::canonical_key(key);
    let detected_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    tx.execute(
        "INSERT INTO sync_conflicts (entity_type,entity_id,local_record,remote_record,remote_version,detected_at) VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT(entity_type,entity_id) DO UPDATE SET local_record=excluded.local_record, remote_record=excluded.remote_record, remote_version=excluded.remote_version, detected_at=excluded.detected_at",
        params![
            record.entity_type.as_str(),
            entity_id,
            local_record,
            serde_json::to_string(&record.payload).unwrap_or_else(|_| "null".to_string()),
            record.version,
            detected_at
        ],
    )?;
    Ok(())
}

fn columns(
    entity: SyncEntityType,
) -> (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
) {
    match entity {
        SyncEntityType::Literature => (
            "literatures",
            &["id"],
            &[
                "id",
                "title",
                "year",
                "month",
                "day",
                "publication_id",
                "volume",
                "issue",
                "pages",
                "abstract_text",
                "doi",
                "arxiv_id",
                "url",
                "rating",
                "reading_status",
                "is_deleted",
                "version",
                "created_at",
                "updated_at",
                "bibtex_data",
            ],
        ),
        SyncEntityType::Publication => (
            "publications",
            &["id"],
            &[
                "id",
                "name",
                "publication_type",
                "abbreviation",
                "publisher",
                "ccf_rank",
                "jcr_rank",
                "cas_rank",
                "is_deleted",
                "version",
                "created_at",
                "updated_at",
            ],
        ),
        SyncEntityType::Author => (
            "authors",
            &["id"],
            &[
                "id",
                "first_name",
                "last_name",
                "middle_name",
                "is_deleted",
                "version",
                "created_at",
                "updated_at",
            ],
        ),
        SyncEntityType::Folder => (
            "folders",
            &["id"],
            &[
                "id",
                "name",
                "folder_type",
                "parent_id",
                "is_deleted",
                "version",
                "created_at",
                "updated_at",
            ],
        ),
        SyncEntityType::Tag => (
            "tags",
            &["id"],
            &[
                "id",
                "name",
                "color",
                "is_deleted",
                "version",
                "created_at",
                "updated_at",
            ],
        ),
        SyncEntityType::Attachment => (
            "attachments",
            &["id"],
            &[
                "id",
                "literature_id",
                "file_path",
                "file_name",
                "file_size",
                "mime_type",
                "etag",
                "hash",
                "is_main",
                "is_deleted",
                "version",
                "created_at",
                "updated_at",
            ],
        ),
        SyncEntityType::Feed => (
            "feeds",
            &["id"],
            &[
                "id",
                "name",
                "title",
                "feed_type",
                "url",
                "last_updated_at",
                "update_interval",
                "is_deleted",
                "version",
                "created_at",
                "updated_at",
            ],
        ),
        SyncEntityType::FeedItem => (
            "feed_items",
            &["id"],
            &[
                "id",
                "title",
                "feed_id",
                "is_read",
                "is_added_to_library",
                "added_at",
                "authors",
                "year",
                "type",
                "journal",
                "publisher",
                "abstract_text",
                "doi",
                "url",
                "volume",
                "issue",
                "pages",
                "published_at",
                "is_deleted",
                "version",
                "updated_at",
            ],
        ),
        SyncEntityType::Annotation => (
            "annotations",
            &["id"],
            &[
                "id",
                "document_id",
                "page",
                "kind",
                "color",
                "range",
                "note",
                "rect_x",
                "rect_y",
                "rect_w",
                "rect_h",
                "is_deleted",
                "version",
                "created_at",
                "updated_at",
            ],
        ),
        SyncEntityType::LiteratureNote => (
            "literature_notes",
            &["id"],
            &[
                "id",
                "literature_id",
                "title",
                "content",
                "sort_order",
                "created_at",
                "updated_at",
                "is_deleted",
                "version",
            ],
        ),
        SyncEntityType::LiteratureAuthor => (
            "literature_authors",
            &["literature_id", "author_id"],
            &[
                "literature_id",
                "author_id",
                "sort_order",
                "is_deleted",
                "version",
                "updated_at",
            ],
        ),
        SyncEntityType::LiteratureFolder => (
            "literature_folders",
            &["literature_id", "folder_id"],
            &[
                "literature_id",
                "folder_id",
                "is_deleted",
                "version",
                "updated_at",
            ],
        ),
        SyncEntityType::LiteratureTag => (
            "literature_tags",
            &["literature_id", "tag_id"],
            &[
                "literature_id",
                "tag_id",
                "is_deleted",
                "version",
                "updated_at",
            ],
        ),
        SyncEntityType::Citation => (
            "literature_citations",
            &["source_id", "target_id"],
            &[
                "source_id",
                "target_id",
                "is_deleted",
                "version",
                "updated_at",
            ],
        ),
    }
}

fn json_value(value: Option<&JsonValue>) -> Value {
    match value {
        None | Some(JsonValue::Null) => Value::Null,
        Some(JsonValue::Bool(v)) => Value::Integer(i64::from(*v)),
        Some(JsonValue::Number(v)) => v
            .as_i64()
            .map(Value::Integer)
            .or_else(|| v.as_f64().map(Value::Real))
            .unwrap_or(Value::Null),
        Some(JsonValue::String(v)) => Value::Text(v.clone()),
        Some(v) => Value::Text(v.to_string()),
    }
}

impl Database {
    pub fn get_download_state(
        &self,
        entity: SyncEntityType,
        key: &SyncEntityKey,
    ) -> rusqlite::Result<Option<(i64, bool)>> {
        self.with_conn(|conn| {
            let (table, keys, values) = match (entity, key) {
                (SyncEntityType::Literature, SyncEntityKey::Id(v)) => {
                    ("literatures", &["id"][..], vec![v.clone()])
                }
                (SyncEntityType::Publication, SyncEntityKey::Id(v)) => {
                    ("publications", &["id"][..], vec![v.clone()])
                }
                (SyncEntityType::Author, SyncEntityKey::Id(v)) => {
                    ("authors", &["id"][..], vec![v.clone()])
                }
                (SyncEntityType::Folder, SyncEntityKey::Id(v)) => {
                    ("folders", &["id"][..], vec![v.clone()])
                }
                (SyncEntityType::Tag, SyncEntityKey::Id(v)) => {
                    ("tags", &["id"][..], vec![v.clone()])
                }
                (SyncEntityType::Attachment, SyncEntityKey::Id(v)) => {
                    ("attachments", &["id"][..], vec![v.clone()])
                }
                (SyncEntityType::Feed, SyncEntityKey::Id(v)) => {
                    ("feeds", &["id"][..], vec![v.clone()])
                }
                (SyncEntityType::FeedItem, SyncEntityKey::Id(v)) => {
                    ("feed_items", &["id"][..], vec![v.clone()])
                }
                (SyncEntityType::Annotation, SyncEntityKey::Id(v)) => {
                    ("annotations", &["id"][..], vec![v.clone()])
                }
                (SyncEntityType::LiteratureNote, SyncEntityKey::Id(v)) => {
                    ("literature_notes", &["id"][..], vec![v.clone()])
                }
                (SyncEntityType::LiteratureAuthor, SyncEntityKey::Relation { left, right }) => (
                    "literature_authors",
                    &["literature_id", "author_id"][..],
                    vec![left.clone(), right.clone()],
                ),
                (SyncEntityType::LiteratureFolder, SyncEntityKey::Relation { left, right }) => (
                    "literature_folders",
                    &["literature_id", "folder_id"][..],
                    vec![left.clone(), right.clone()],
                ),
                (SyncEntityType::LiteratureTag, SyncEntityKey::Relation { left, right }) => (
                    "literature_tags",
                    &["literature_id", "tag_id"][..],
                    vec![left.clone(), right.clone()],
                ),
                (SyncEntityType::Citation, SyncEntityKey::Relation { left, right }) => (
                    "literature_citations",
                    &["source_id", "target_id"][..],
                    vec![left.clone(), right.clone()],
                ),
                _ => return Err(rusqlite::Error::InvalidQuery),
            };
            let where_clause = keys
                .iter()
                .enumerate()
                .map(|(i, k)| format!("`{k}` = ?{}", i + 1))
                .collect::<Vec<_>>()
                .join(" AND ");
            let sql =
                format!("SELECT synced_version, is_dirty FROM `{table}` WHERE {where_clause}");
            let params = values.iter().map(String::as_str).collect::<Vec<_>>();
            conn.query_row(&sql, rusqlite::params_from_iter(params), |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
        })
    }

    /// 在同一个事务中读取当前状态、执行服务层选择的操作。
    /// 裁决函数仅接收纯数据，不能访问连接；事务边界始终由数据库持有。
    pub fn apply_remote_download_atomically(
        &self,
        records: &[RemoteRecord],
        decide: fn(Option<LocalRecordState>, i64) -> DownloadAction,
    ) -> rusqlite::Result<DownloadApplyOutcome> {
        self.with_transaction(|tx| {
            let mut outcome = DownloadApplyOutcome::default();
            for (batch_index, record) in records.iter().enumerate() {
                let entity = record.entity_type;
                let key = record.key().ok_or(RemoteRecordValidationError {
                    entity_type: entity,
                    batch_index,
                    reason: "remote_record_missing_key",
                    kind_encoding: None,
                    rect_presence: None,
                    field: None,
                })?;
                let state = local_state_tx(tx, entity, &key)?;
                match decide(state, record.version) {
                    DownloadAction::Apply => {
                        // 即使服务层错误地选择覆盖，条件写入也不得覆盖脏记录。
                        if upsert_remote_record(tx, record, batch_index, true)? != 1 {
                            return Err(rusqlite::Error::StatementChangedRows(0));
                        }
                        outcome.applied += 1;
                    }
                    DownloadAction::Conflict => {
                        let local_record = local_row_json_tx(tx, entity, &key)?
                            .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
                        insert_download_conflict_tx(tx, record, &key, local_record)?;
                        outcome.conflicts += 1;
                    }
                    DownloadAction::Skip => outcome.skipped += 1,
                    DownloadAction::VersionRegression => outcome.version_regressions += 1,
                }
            }
            Ok(outcome)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Database;

    #[test]
    fn bibtex_payload_validation_preserves_supported_data_and_rejects_invalid() {
        let data = models::BibtexData::from_legacy_type("conference");
        let object = serde_json::to_value(&data).unwrap();
        assert!(validate_bibtex_value(&object).is_ok());
        assert!(validate_bibtex_value(&JsonValue::String(object.to_string())).is_ok());
        assert!(validate_bibtex_value(&JsonValue::Null).is_ok());
        assert!(validate_bibtex_value(&serde_json::json!({"schema_version": 2})).is_err());
        assert!(validate_bibtex_value(&serde_json::json!("{invalid")).is_err());
    }

    #[test]
    fn bibtex_data_survives_snapshot_and_download() {
        let source = Database::new(":memory:").unwrap();
        let destination = Database::new(":memory:").unwrap();
        let id = "91370046-7b9c-4663-ab5a-c3d9e361316a";
        let mut literature = models::create_literature(id, "Example");
        let mut bibtex = models::BibtexData::from_legacy_type("conference");
        bibtex.editors.push(models::BibtexEditor::Organization {
            name: "Editorial Group".into(),
            source: None,
        });
        bibtex.unknown_fields.insert(
            "custom".into(),
            models::BibtexUnknownField {
                value: "preserve".into(),
            },
        );
        bibtex.source = Some(models::BibtexSource {
            original_booktitle: Some("Original proceedings".into()),
            ..Default::default()
        });
        literature.bibtex_data = Some(bibtex.clone());
        source.insert_literature(&literature).unwrap();
        let records = source.read_sync_snapshot().unwrap();
        let record = records
            .into_iter()
            .find(|record| {
                record.entity_type == SyncEntityType::Literature && record.payload["id"] == id
            })
            .unwrap();
        assert!(record.payload.get("type").is_none());
        destination
            .apply_remote_download_atomically(std::slice::from_ref(&record), |_, _| {
                DownloadAction::Apply
            })
            .unwrap();
        let result = destination
            .read_sync_snapshot()
            .unwrap()
            .into_iter()
            .find(|record| {
                record.entity_type == SyncEntityType::Literature && record.payload["id"] == id
            })
            .unwrap();
        let restored: models::BibtexData =
            serde_json::from_str(result.payload["bibtex_data"].as_str().unwrap()).unwrap();
        assert_eq!(restored, bibtex);
        destination
            .with_conn(|conn| {
                conn.execute(
                    "ALTER TABLE literatures ADD COLUMN type TEXT NOT NULL DEFAULT 'other'",
                    [],
                )?;
                conn.execute("UPDATE literatures SET type='thesis' WHERE id=?1", [id])?;
                Ok(())
            })
            .unwrap();
        destination
            .apply_remote_download_atomically(std::slice::from_ref(&record), |_, _| {
                DownloadAction::Apply
            })
            .unwrap();
        let historical: String = destination
            .with_conn(|conn| {
                conn.query_row("SELECT type FROM literatures WHERE id=?1", [id], |row| {
                    row.get(0)
                })
            })
            .unwrap();
        assert_eq!(historical, "thesis");
        let mut invalid = record;
        invalid.payload["bibtex_data"] = serde_json::json!("{invalid");
        assert!(
            destination
                .apply_remote_download_atomically(&[invalid], |_, _| DownloadAction::Apply)
                .is_err()
        );
        let unchanged = destination
            .read_sync_snapshot()
            .unwrap()
            .into_iter()
            .find(|row| row.entity_type == SyncEntityType::Literature && row.payload["id"] == id)
            .unwrap();
        assert_eq!(
            unchanged.payload["bibtex_data"],
            result.payload["bibtex_data"]
        );
    }

    fn tag_record(id: &str, version: i64, name: &str) -> RemoteRecord {
        RemoteRecord {
            entity_type: SyncEntityType::Tag,
            version,
            payload: serde_json::json!({
                "id": id,
                "name": name,
                "color": "#3182ce",
                "is_deleted": false,
                "version": version,
                "created_at": 0,
                "updated_at": 0
            }),
        }
    }

    #[test]
    fn invalid_record_is_rejected() {
        let db = Database::new(":memory:").unwrap();

        let record = RemoteRecord {
            entity_type: SyncEntityType::Tag,
            version: 1,
            payload: serde_json::json!({"id":"x"}),
        };
        assert!(
            db.apply_remote_download_atomically(&[record], |_, _| DownloadAction::Apply)
                .is_err()
        );
    }

    #[test]
    fn canonical_and_legacy_annotations_normalize_and_apply_cleanly() {
        let db = Database::new(":memory:").unwrap();
        let canonical_rect = RemoteRecord {
            entity_type: SyncEntityType::Annotation,
            version: 2,
            payload: serde_json::json!({
                "id": "306fb20b-2283-4729-b25b-57307e8ea6e4",
                "document_id": "6bd5192b-22ef-464d-a14c-7d8683a71083",
                "page": 1,
                "kind": "Rectangle",
                "color": "Yellow",
                "range": null,
                "note": "sample",
                "rect_x": 10.0,
                "rect_y": 20.0,
                "rect_w": 30.0,
                "rect_h": 40.0,
                "is_deleted": false,
                "version": 2,
                "created_at": 100,
                "updated_at": 200
            }),
        };
        let legacy_rect = RemoteRecord {
            entity_type: SyncEntityType::Annotation,
            version: 3,
            payload: serde_json::json!({
                "id": "f839487e-f079-4ba2-b28b-1fd1b02d04bb",
                "document_id": "6bd5192b-22ef-464d-a14c-7d8683a71083",
                "page": 2,
                "kind": {"Rectangle": {"x": 5.0, "y": 6.0, "w": 7.0, "h": 8.0}},
                "color": "Blue",
                "range": null,
                "note": null,
                "rect_x": null,
                "rect_y": null,
                "rect_w": null,
                "rect_h": null,
                "is_deleted": false,
                "version": 3,
                "created_at": 300,
                "updated_at": 400
            }),
        };
        let applied = db
            .apply_remote_download_atomically(&[canonical_rect, legacy_rect], |_, _| {
                DownloadAction::Apply
            })
            .unwrap();
        assert_eq!(applied.applied, 2);
    }

    #[test]
    fn annotation_validation_errors_give_descriptive_reasons() {
        let missing_rect = serde_json::json!({
            "id": "ann-bad-1",
            "document_id": "6bd5192b-22ef-464d-a14c-7d8683a71083",
            "page": 1,
            "kind": "Rectangle",
            "color": "Red",
            "range": null,
            "note": null,
            "rect_x": 1.0,
            "rect_y": null,
            "rect_w": 3.0,
            "rect_h": 4.0,
            "is_deleted": false,
            "version": 1,
            "created_at": 0,
            "updated_at": 0
        });
        let err = normalize_annotation_payload(&missing_rect, 0).unwrap_err();
        assert_eq!(err.reason, "missing_rectangle_coordinate");

        let highlight_with_rect = serde_json::json!({
            "id": "ann-bad-2",
            "document_id": "6bd5192b-22ef-464d-a14c-7d8683a71083",
            "page": 1,
            "kind": "Highlight",
            "color": "Green",
            "range": null,
            "note": null,
            "rect_x": 1.0,
            "rect_y": 2.0,
            "rect_w": 3.0,
            "rect_h": 4.0,
            "is_deleted": false,
            "version": 1,
            "created_at": 0,
            "updated_at": 0
        });
        let err2 = normalize_annotation_payload(&highlight_with_rect, 1).unwrap_err();
        assert_eq!(err2.reason, "non_rectangle_has_coordinates");

        let mismatch_rect = serde_json::json!({
            "id": "ann-bad-3",
            "document_id": "6bd5192b-22ef-464d-a14c-7d8683a71083",
            "page": 1,
            "kind": {"Rectangle": {"x": 1.0, "y": 2.0, "w": 3.0, "h": 4.0}},
            "color": "Purple",
            "range": null,
            "note": null,
            "rect_x": 99.0,
            "rect_y": 2.0,
            "rect_w": 3.0,
            "rect_h": 4.0,
            "is_deleted": false,
            "version": 1,
            "created_at": 0,
            "updated_at": 0
        });
        let err3 = normalize_annotation_payload(&mismatch_rect, 2).unwrap_err();
        assert_eq!(err3.reason, "legacy_rectangle_coordinate_mismatch");
    }

    #[test]
    fn mixed_valid_and_invalid_batch_rolls_back_completely() {
        let db = Database::new(":memory:").unwrap();

        let valid_tag = RemoteRecord {
            entity_type: SyncEntityType::Tag,
            version: 1,
            payload: serde_json::json!({
                "id": "a78a3f31-37f5-45ab-9cea-a2e63d1f8b2b",
                "name": "Rust",
                "color": "#fff",
                "is_deleted": false,
                "version": 1,
                "created_at": 0,
                "updated_at": 0
            }),
        };
        let bad_annotation = RemoteRecord {
            entity_type: SyncEntityType::Annotation,
            version: 1,
            payload: serde_json::json!({
                "id": "ann-bad",
                "document_id": "6bd5192b-22ef-464d-a14c-7d8683a71083",
                "page": 1,
                "kind": "UnknownKind",
                "color": "Yellow",
                "range": null,
                "note": null,
                "rect_x": null,
                "rect_y": null,
                "rect_w": null,
                "rect_h": null,
                "is_deleted": false,
                "version": 1,
                "created_at": 0,
                "updated_at": 0
            }),
        };
        let err = db
            .apply_remote_download_atomically(&[valid_tag, bad_annotation], |_, _| {
                DownloadAction::Apply
            })
            .unwrap_err();
        let err_msg = err.to_string();
        assert!(err_msg.contains("invalid_remote_record"));
        assert!(err_msg.contains("reason=unknown_annotation_kind"));
        let tag_exists = db
            .with_conn(|conn| {
                conn.query_row(
                    "SELECT id FROM tags WHERE id='a78a3f31-37f5-45ab-9cea-a2e63d1f8b2b'",
                    [],
                    |_| Ok(()),
                )
                .optional()
            })
            .unwrap();
        assert!(tag_exists.is_none());
    }

    #[test]
    fn invalid_field_types_and_overflows_are_rejected_without_silent_truncation() {
        let page_overflow = serde_json::json!({
            "id": "ann-overflow-1",
            "document_id": "6bd5192b-22ef-464d-a14c-7d8683a71083",
            "page": 70000,
            "kind": "Highlight",
            "color": "Yellow",
            "range": null,
            "note": null,
            "rect_x": null,
            "rect_y": null,
            "rect_w": null,
            "rect_h": null,
            "is_deleted": false,
            "version": 1,
            "created_at": 0,
            "updated_at": 0
        });
        let err = normalize_annotation_payload(&page_overflow, 0).unwrap_err();
        assert_eq!(err.reason, "invalid_field_type");
        assert_eq!(err.field, Some("page"));

        let version_overflow = serde_json::json!({
            "id": "ann-overflow-2",
            "document_id": "6bd5192b-22ef-464d-a14c-7d8683a71083",
            "page": 1,
            "kind": "Highlight",
            "color": "Yellow",
            "range": null,
            "note": null,
            "rect_x": null,
            "rect_y": null,
            "rect_w": null,
            "rect_h": null,
            "is_deleted": false,
            "version": (i32::MAX as i64) + 10,
            "created_at": 0,
            "updated_at": 0
        });
        let err2 = normalize_annotation_payload(&version_overflow, 0).unwrap_err();
        assert_eq!(err2.reason, "invalid_field_type");
        assert_eq!(err2.field, Some("version"));

        let non_string_note = serde_json::json!({
            "id": "ann-bad-note",
            "document_id": "6bd5192b-22ef-464d-a14c-7d8683a71083",
            "page": 1,
            "kind": "Highlight",
            "color": "Yellow",
            "range": null,
            "note": 12345,
            "rect_x": null,
            "rect_y": null,
            "rect_w": null,
            "rect_h": null,
            "is_deleted": false,
            "version": 1,
            "created_at": 0,
            "updated_at": 0
        });
        let err3 = normalize_annotation_payload(&non_string_note, 0).unwrap_err();
        assert_eq!(err3.reason, "invalid_field_type");
        assert_eq!(err3.field, Some("note"));
    }

    #[test]
    fn is_deleted_accepts_bool_and_zero_one_numbers_and_rejects_others() {
        let base = serde_json::json!({
            "id": "ann-del-test",
            "document_id": "6bd5192b-22ef-464d-a14c-7d8683a71083",
            "page": 1,
            "kind": "Highlight",
            "color": "Yellow",
            "range": null,
            "note": null,
            "rect_x": null,
            "rect_y": null,
            "rect_w": null,
            "rect_h": null,
            "version": 1,
            "created_at": 0,
            "updated_at": 0
        });

        // 1. Bool(true/false) -> true/false
        let mut t1 = base.clone();
        t1["is_deleted"] = serde_json::json!(true);
        let (dto1, _) = normalize_annotation_payload(&t1, 0).unwrap();
        assert!(dto1.is_deleted);

        let mut t2 = base.clone();
        t2["is_deleted"] = serde_json::json!(false);
        let (dto2, _) = normalize_annotation_payload(&t2, 0).unwrap();
        assert!(!dto2.is_deleted);

        // 2. Number(0) -> false, Number(1) -> true
        let mut t3 = base.clone();
        t3["is_deleted"] = serde_json::json!(0);
        let (dto3, _) = normalize_annotation_payload(&t3, 0).unwrap();
        assert!(!dto3.is_deleted);

        let mut t4 = base.clone();
        t4["is_deleted"] = serde_json::json!(1);
        let (dto4, _) = normalize_annotation_payload(&t4, 0).unwrap();
        assert!(dto4.is_deleted);

        // 3. Other Numbers -> invalid_field_type
        let mut t5 = base.clone();
        t5["is_deleted"] = serde_json::json!(2);
        let err5 = normalize_annotation_payload(&t5, 0).unwrap_err();
        assert_eq!(err5.reason, "invalid_field_type");
        assert_eq!(err5.field, Some("is_deleted"));

        let mut t6 = base.clone();
        t6["is_deleted"] = serde_json::json!(-1);
        let err6 = normalize_annotation_payload(&t6, 0).unwrap_err();
        assert_eq!(err6.reason, "invalid_field_type");
        assert_eq!(err6.field, Some("is_deleted"));

        // 4. String("0") or other types -> invalid_field_type
        let mut t7 = base.clone();
        t7["is_deleted"] = serde_json::json!("0");
        let err7 = normalize_annotation_payload(&t7, 0).unwrap_err();
        assert_eq!(err7.reason, "invalid_field_type");
        assert_eq!(err7.field, Some("is_deleted"));
    }
    #[test]
    fn full_snapshot_includes_clean_rows_tombstones_and_conflicted_rows() {
        let db = Database::new(":memory:").unwrap();
        let clean = db.create_tag("clean", None).unwrap();
        let deleted = db.create_tag("deleted", None).unwrap();
        db.delete_tag(&deleted.id).unwrap();
        db.set_synced_version(SyncEntityType::Tag, &SyncEntityKey::Id(clean.id.clone()), 7)
            .unwrap();
        db.with_conn(|conn| {
            conn.execute("UPDATE tags SET is_dirty=0 WHERE id=?1", [&clean.id])
                .map(|_| ())
        })
        .unwrap();
        db.save_sync_conflict(&crate::SyncConflict {
            entity_type: "tags".into(),
            entity_id: clean.id.clone(),
            local_record: "{}".into(),
            remote_record: "{}".into(),
            remote_version: 8,
            detected_at: 0,
        })
        .unwrap();
        let records = db.read_sync_snapshot().unwrap();
        assert!(records.iter().any(|r| r.payload["id"] == clean.id));
        assert!(
            records
                .iter()
                .any(|r| r.payload["id"] == deleted.id && r.payload["is_deleted"] == 1)
        );
    }

    #[test]
    fn confirmed_cloud_copy_replaces_local_dirty_data_and_removes_local_only_rows() {
        let db = Database::new(":memory:").unwrap();
        let local = db.create_tag("local-only", None).unwrap();
        let revision = db.begin_database_setup().unwrap();
        let batch = vec![tag_record(
            "896dda52-1362-4192-ba82-e7830e9da4e9",
            3,
            "cloud-name",
        )];
        db.replace_from_remote(&batch, "target", revision).unwrap();
        let tags = db.get_all_tags_with_counts().unwrap();
        assert!(!tags.iter().any(|(tag, _)| tag.id == local.id));
        assert!(
            tags.iter()
                .any(|(tag, _)| tag.id == "896dda52-1362-4192-ba82-e7830e9da4e9"
                    && tag.name == "cloud-name")
        );
        assert_eq!(
            db.get_download_state(
                SyncEntityType::Tag,
                &SyncEntityKey::Id("896dda52-1362-4192-ba82-e7830e9da4e9".into())
            )
            .unwrap(),
            Some((3, false))
        );
        let state = db.get_local_sync_state().unwrap();
        assert_eq!(state.target.as_deref(), Some("target"));
        assert!(!state.setup_pending);
    }

    #[test]
    fn invalid_cloud_replacement_rolls_back_rows_and_keeps_setup_pending() {
        let db = Database::new(":memory:").unwrap();
        let local = db.create_tag("keep-me", None).unwrap();
        let revision = db.begin_database_setup().unwrap();
        let batch = vec![
            tag_record("valid", 1, "valid"),
            RemoteRecord {
                entity_type: SyncEntityType::Tag,
                version: 1,
                payload: serde_json::json!({"id":"invalid"}),
            },
        ];
        assert!(db.replace_from_remote(&batch, "target", revision).is_err());
        let tags = db.get_all_tags_with_counts().unwrap();
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].0.id, local.id);
        assert!(db.get_local_sync_state().unwrap().setup_pending);
        assert_eq!(db.get_local_sync_state().unwrap().target, None);
    }

    #[test]
    fn cloud_replacement_refuses_edits_made_during_download() {
        let db = Database::new(":memory:").unwrap();
        let revision = db.begin_database_setup().unwrap();
        let tag = db.create_tag("new-edit", None).unwrap();
        let batch = vec![];
        assert!(db.replace_from_remote(&batch, "target", revision).is_err());
        assert_eq!(db.get_all_tags_with_counts().unwrap()[0].0.id, tag.id);
    }

    #[test]
    fn local_copy_rebases_uploaded_rows_but_preserves_newer_edits() {
        let db = Database::new(":memory:").unwrap();
        let tag = db.create_tag("snapshot", None).unwrap();
        let unchanged = db.create_tag("unchanged", None).unwrap();
        db.begin_database_setup().unwrap();
        let records = db.read_sync_snapshot().unwrap();
        db.with_conn(|conn| conn.execute("UPDATE tags SET name='edited-during-upload',version=version+1,is_dirty=1 WHERE id=?1", [&tag.id]).map(|_| ())).unwrap();
        db.confirm_remote_replacement(&records, "target").unwrap();
        assert_eq!(
            db.get_download_state(SyncEntityType::Tag, &SyncEntityKey::Id(tag.id))
                .unwrap(),
            Some((1, true))
        );
        assert_eq!(
            db.get_download_state(SyncEntityType::Tag, &SyncEntityKey::Id(unchanged.id))
                .unwrap(),
            Some((1, false))
        );
        assert!(!db.get_local_sync_state().unwrap().setup_pending);
    }
}
