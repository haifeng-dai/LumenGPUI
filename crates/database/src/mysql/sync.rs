//! 原子数据库同步原语。
//!
//! 这些接口只负责逐记录版本、快照和条件读写，不参与同步编排。

use anyhow::{Result, anyhow};
use models::{
    Annotation, Attachment, Author, Citation, Feed, FeedItem, Folder, Literature, LiteratureNote,
    Publication, Tag,
};
use mysql_async::{Params, TxOpts, Value as MySqlValue, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use std::future::Future;
use std::time::Instant;

use super::MySqlManager;

pub(super) fn mysql_error_category(error: &anyhow::Error) -> &'static str {
    let text = error.root_cause().to_string().to_ascii_lowercase();
    if text.contains("read-only") || text.contains("not read-only") {
        "read_only"
    } else if text.contains("timeout") || text.contains("timed out") {
        "timeout"
    } else if text.contains("connection") || text.contains("connect") {
        "connection"
    } else {
        "unknown"
    }
}

async fn trace_mysql_operation<T, F, Fut>(
    run_id: Option<&str>,
    operation: &str,
    future: F,
) -> Result<T>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<T>>,
{
    let Some(run_id) = run_id else {
        return future().await;
    };
    let started = Instant::now();
    log::info!("[Sync][run={run_id}][stage=mysql] event=start elapsed_ms=0 operation={operation}");
    let result = future().await;
    let elapsed_ms = started.elapsed().as_millis();
    match &result {
        Ok(_) => log::info!(
            "[Sync][run={run_id}][stage=mysql] event=complete elapsed_ms={elapsed_ms} operation={operation}"
        ),
        Err(error) => log::warn!(
            "[Sync][run={run_id}][stage=mysql] event=failed elapsed_ms={elapsed_ms} operation={operation} error_category={}",
            mysql_error_category(error)
        ),
    }
    result
}

use crate::SyncEntityType;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VersionedWriteResult {
    Applied {
        version: i32,
    },
    VersionConflict {
        current_version: Option<i32>,
        remote_record: Option<crate::RemoteRecord>,
    },
}

/// 新同步写入的受限 payload。调用方只能选择已知实体类别，SQL 列集合由
/// `entity_spec` 固定，payload 仅承载该实体的序列化业务字段。
#[derive(Clone, Debug)]
pub enum SyncEntityPayload {
    Literature(Box<Literature>),
    Publication(Publication),
    Author(Author),
    LiteratureAuthor(RelationAuthor),
    Folder(Folder),
    LiteratureFolder(RelationFolder),
    Tag(Tag),
    LiteratureTag(RelationTag),
    Attachment(Attachment),
    Feed(Feed),
    FeedItem(FeedItem),
    Citation(Citation),
    Annotation(RemoteAnnotationPayload),
    LiteratureNote(LiteratureNote),
}

/// Flat storage representation shared by the MySQL and SQLite annotation
/// schemas. It keeps rectangle coordinates nullable outside the domain model.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RemoteAnnotationPayload {
    pub id: String,
    pub document_id: String,
    pub page: u16,
    pub kind: String,
    pub color: String,
    pub range: Option<String>,
    pub note: Option<String>,
    pub rect_x: Option<f32>,
    pub rect_y: Option<f32>,
    pub rect_w: Option<f32>,
    pub rect_h: Option<f32>,
    pub is_deleted: bool,
    pub version: i32,
    pub created_at: i64,
    pub updated_at: i64,
}

impl From<Annotation> for RemoteAnnotationPayload {
    fn from(annotation: Annotation) -> Self {
        Self::from(&annotation)
    }
}

impl From<&Annotation> for RemoteAnnotationPayload {
    fn from(annotation: &Annotation) -> Self {
        let (kind, rect_x, rect_y, rect_w, rect_h) = match annotation.kind {
            models::AnnotationKind::Highlight => ("Highlight", None, None, None, None),
            models::AnnotationKind::Underline => ("Underline", None, None, None, None),
            models::AnnotationKind::Rectangle { x, y, w, h } => {
                ("Rectangle", Some(x), Some(y), Some(w), Some(h))
            }
        };
        Self {
            id: annotation.id.clone(),
            document_id: annotation.document_id.clone(),
            page: annotation.page,
            kind: kind.to_string(),
            color: format!("{:?}", annotation.color),
            range: annotation
                .range
                .as_ref()
                .and_then(|v| serde_json::to_string(v).ok()),
            note: annotation.note.clone(),
            rect_x,
            rect_y,
            rect_w,
            rect_h,
            is_deleted: annotation.is_deleted,
            version: annotation.version,
            created_at: annotation.created_at,
            updated_at: annotation.updated_at,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct RelationAuthor {
    pub literature_id: String,
    pub author_id: String,
    pub sort_order: i32,
    pub is_deleted: bool,
    pub version: i32,
    pub updated_at: i64,
}
#[derive(Clone, Debug, Serialize)]
pub struct RelationFolder {
    pub literature_id: String,
    pub folder_id: String,
    pub is_deleted: bool,
    pub version: i32,
    pub updated_at: i64,
}
#[derive(Clone, Debug, Serialize)]
pub struct RelationTag {
    pub literature_id: String,
    pub tag_id: String,
    pub is_deleted: bool,
    pub version: i32,
    pub updated_at: i64,
}

impl SyncEntityPayload {
    pub fn entity_type(&self) -> SyncEntityType {
        match self {
            Self::Literature(_) => SyncEntityType::Literature,
            Self::Publication(_) => SyncEntityType::Publication,
            Self::Author(_) => SyncEntityType::Author,
            Self::LiteratureAuthor(_) => SyncEntityType::LiteratureAuthor,
            Self::Folder(_) => SyncEntityType::Folder,
            Self::LiteratureFolder(_) => SyncEntityType::LiteratureFolder,
            Self::Tag(_) => SyncEntityType::Tag,
            Self::LiteratureTag(_) => SyncEntityType::LiteratureTag,
            Self::Attachment(_) => SyncEntityType::Attachment,
            Self::Feed(_) => SyncEntityType::Feed,
            Self::FeedItem(_) => SyncEntityType::FeedItem,
            Self::Citation(_) => SyncEntityType::Citation,
            Self::Annotation(_) => SyncEntityType::Annotation,
            Self::LiteratureNote(_) => SyncEntityType::LiteratureNote,
        }
    }

    pub fn value(&self) -> JsonValue {
        match self {
            Self::Literature(v) => serde_json::to_value(v),
            Self::Publication(v) => serde_json::to_value(v),
            Self::Author(v) => serde_json::to_value(v),
            Self::Folder(v) => serde_json::to_value(v),
            Self::Tag(v) => serde_json::to_value(v),
            Self::Attachment(v) => serde_json::to_value(v),
            Self::Feed(v) => serde_json::to_value(v),
            Self::FeedItem(v) => serde_json::to_value(v),
            Self::Citation(v) => serde_json::to_value(v),
            Self::Annotation(v) => serde_json::to_value(v),
            Self::LiteratureNote(v) => serde_json::to_value(v),
            Self::LiteratureAuthor(v) => serde_json::to_value(v),
            Self::LiteratureFolder(v) => serde_json::to_value(v),
            Self::LiteratureTag(v) => serde_json::to_value(v),
        }
        .expect("database sync payload models are serializable")
    }
}

pub(super) fn entity_spec(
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
                "type",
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
    }
}

impl MySqlManager {
    /// Read all remote keys and versions from one consistent snapshot, including tombstones.
    pub async fn read_sync_index(
        &self,
        run_id: Option<&str>,
    ) -> Result<Vec<models::sync::SyncRecordVersion>> {
        use models::sync::{SyncEntityKey, SyncRecordVersion};
        let pool = self.get_pool().await?;
        let mut conn = pool.get_conn().await?;
        self.verify_sync_connection(&mut conn).await?;
        begin_read_snapshot(&mut conn, run_id).await?;
        let result = async {
            let mut entries = Vec::new();
            for entity_type in SyncEntityType::ALL {
                let (table, keys, _) = entity_spec(entity_type);
                let fields = keys
                    .iter()
                    .map(|key| format!("`{key}`"))
                    .collect::<Vec<_>>()
                    .join(",");
                let operation = format!("index_read_{table}");
                let rows: Vec<mysql_async::Row> =
                    trace_mysql_operation(run_id, &operation, || async {
                        conn.query(format!("SELECT {fields},version FROM `{table}`"))
                            .await
                            .map_err(Into::into)
                    })
                    .await?;
                for row in rows {
                    let id = row
                        .get_opt::<String, _>(0)
                        .transpose()?
                        .ok_or_else(|| anyhow!("missing remote key"))?;
                    let key = if keys.len() == 1 {
                        SyncEntityKey::Id(id)
                    } else {
                        SyncEntityKey::Relation {
                            left: id,
                            right: row
                                .get_opt::<String, _>(1)
                                .transpose()?
                                .ok_or_else(|| anyhow!("missing remote relation key"))?,
                        }
                    };
                    let version = row
                        .get_opt::<i64, _>(keys.len())
                        .transpose()?
                        .filter(|v| *v > 0)
                        .ok_or_else(|| anyhow!("invalid remote version"))?;
                    entries.push(SyncRecordVersion {
                        entity_type,
                        key,
                        version,
                    });
                }
            }
            Ok(entries)
        }
        .await;
        finish_read_snapshot(&mut conn, result, run_id).await
    }

    /// Read only the requested business records, in bounded parameterized batches.
    pub async fn read_sync_records(
        &self,
        entries: &[models::sync::SyncRecordVersion],
        run_id: Option<&str>,
    ) -> Result<Vec<crate::RemoteRecord>> {
        use models::sync::SyncEntityKey;
        if entries.is_empty() {
            return Ok(Vec::new());
        }
        let pool = self.get_pool().await?;
        let mut conn = pool.get_conn().await?;
        self.verify_sync_connection(&mut conn).await?;
        begin_read_snapshot(&mut conn, run_id).await?;
        let result = async {
            let mut records = Vec::new();
            for entity in SyncEntityType::ALL {
                let (table, keys, columns) = entity_spec(entity);
                let selected: Vec<_> = entries
                    .iter()
                    .filter(|entry| entry.entity_type == entity)
                    .collect();
                let fields = columns
                    .iter()
                    .map(|column| format!("`{column}`"))
                    .collect::<Vec<_>>()
                    .join(",");
                let predicate = keys
                    .iter()
                    .map(|key| format!("`{key}`=?"))
                    .collect::<Vec<_>>()
                    .join(" AND ");
                for batch in selected.chunks(100) {
                    let mut params = Vec::new();
                    for entry in batch {
                        match &entry.key {
                            SyncEntityKey::Id(id) if keys.len() == 1 => {
                                params.push(MySqlValue::Bytes(id.as_bytes().to_vec()))
                            }
                            SyncEntityKey::Relation { left, right } if keys.len() == 2 => {
                                params.push(MySqlValue::Bytes(left.as_bytes().to_vec()));
                                params.push(MySqlValue::Bytes(right.as_bytes().to_vec()));
                            }
                            _ => return Err(anyhow!("invalid sync key for entity")),
                        }
                    }
                    let predicates = std::iter::repeat_n(format!("({predicate})"), batch.len())
                        .collect::<Vec<_>>()
                        .join(" OR ");
                    let operation = format!("records_read_{table}");
                    let rows = trace_mysql_operation(run_id, &operation, || async {
                        conn.exec::<mysql_async::Row, _, _>(
                            format!("SELECT {fields} FROM `{table}` WHERE {predicates}"),
                            Params::Positional(params),
                        )
                        .await
                        .map_err(Into::into)
                    })
                    .await?;
                    records.extend(decode_entity_rows(entity, rows)?);
                }
            }
            Ok(records)
        }
        .await;
        finish_read_snapshot(&mut conn, result, run_id).await
    }

    /// Explicitly confirmed complete cloud adoption uses the same row decoder.
    pub async fn read_sync_snapshot(
        &self,
        run_id: Option<&str>,
    ) -> Result<Vec<crate::RemoteRecord>> {
        let pool = self.get_pool().await?;
        let mut conn = pool.get_conn().await?;
        self.verify_sync_connection(&mut conn).await?;
        begin_read_snapshot(&mut conn, run_id).await?;
        let result = async {
            let mut records = Vec::new();
            for entity in SyncEntityType::ALL {
                let operation = format!("snapshot_read_entity_rows_{}", entity.as_str());
                records.extend(
                    trace_mysql_operation(run_id, &operation, || async {
                        read_entity_rows(&mut conn, entity, None).await
                    })
                    .await?,
                );
            }
            Ok(records)
        }
        .await;
        finish_read_snapshot(&mut conn, result, run_id).await
    }

    /// 安全写入一个完整实体：版本检查、业务列写入和变化清单写入共享一个事务。
    pub async fn write_versioned_entity(
        &self,
        payload: &SyncEntityPayload,
        expected_version: i32,
        run_id: Option<&str>,
    ) -> Result<VersionedWriteResult> {
        if expected_version < 0 {
            return Err(anyhow!("expected version cannot be negative"));
        }
        let entity = payload.entity_type();
        let (table, keys, columns) = entity_spec(entity);
        let value = normalized_payload(payload);
        validate_fields(&value, columns)?;
        let new_version = next_remote_version(expected_version)?;
        value
            .get("version")
            .and_then(JsonValue::as_i64)
            .ok_or_else(|| anyhow!("sync payload is missing integer version"))?;
        let payload_param = || typed_params(&value, columns, new_version);
        let where_clause = keys
            .iter()
            .map(|key| format!("`{key}` = :{key}"))
            .collect::<Vec<_>>()
            .join(" AND ");
        let pool = self.get_pool().await?;
        let mut conn = pool.get_conn().await?;
        self.verify_sync_connection(&mut conn).await?;
        let mut tx = trace_mysql_operation(run_id, "upload_start_transaction", || async {
            conn.start_transaction(TxOpts::default())
                .await
                .map_err(Into::into)
        })
        .await?;
        let current: Option<i32> =
            trace_mysql_operation(run_id, "upload_version_check", || async {
                tx.exec_first(
                    format!("SELECT `version` FROM `{table}` WHERE {where_clause} FOR UPDATE"),
                    payload_param(),
                )
                .await
                .map_err(Into::into)
            })
            .await?;
        if current.is_some() && current != Some(expected_version) {
            let (_, _, columns) = entity_spec(entity);
            let select = columns
                .iter()
                .map(|column| format!("`{column}`"))
                .collect::<Vec<_>>()
                .join(",");
            let rows = tx
                .exec(
                    format!("SELECT {select} FROM `{table}` WHERE {where_clause} FOR UPDATE"),
                    payload_param(),
                )
                .await?;
            let remote_record = decode_entity_rows(entity, rows)?.into_iter().next();
            tx.rollback().await?;
            return Ok(VersionedWriteResult::VersionConflict {
                current_version: current,
                remote_record,
            });
        }
        if current.is_none() && expected_version != 0 {
            tx.rollback().await?;
            return Ok(VersionedWriteResult::VersionConflict {
                current_version: None,
                remote_record: None,
            });
        }
        let values = columns
            .iter()
            .map(|column| format!(":{column}"))
            .collect::<Vec<_>>();
        if current.is_none() {
            trace_mysql_operation(run_id, "upload_business_row_write", || async {
                tx.exec_drop(
                    format!(
                        "INSERT INTO `{table}` ({}) VALUES ({})",
                        columns
                            .iter()
                            .map(|c| format!("`{c}`"))
                            .collect::<Vec<_>>()
                            .join(", "),
                        values.join(", ")
                    ),
                    payload_param(),
                )
                .await
                .map_err(Into::into)
            })
            .await?;
        } else {
            let assignments = columns
                .iter()
                .filter(|column| !keys.contains(column))
                .map(|column| format!("`{column}` = :{column}"))
                .collect::<Vec<_>>();
            trace_mysql_operation(run_id, "upload_business_row_write", || async {
                tx.exec_drop(
                    format!(
                        "UPDATE `{table}` SET {} WHERE {where_clause}",
                        assignments.join(", ")
                    ),
                    payload_param(),
                )
                .await
                .map_err(Into::into)
            })
            .await?;
        }
        trace_mysql_operation(run_id, "upload_commit", || async {
            tx.commit().await.map_err(Into::into)
        })
        .await?;
        Ok(VersionedWriteResult::Applied {
            version: new_version,
        })
    }
}

async fn begin_read_snapshot(conn: &mut mysql_async::Conn, run_id: Option<&str>) -> Result<()> {
    trace_mysql_operation(run_id, "read_snapshot_isolation", || async {
        conn.query_drop("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
            .await
            .map_err(Into::into)
    })
    .await?;
    trace_mysql_operation(run_id, "read_snapshot_begin", || async {
        conn.query_drop("START TRANSACTION WITH CONSISTENT SNAPSHOT")
            .await
            .map_err(Into::into)
    })
    .await
}

async fn finish_read_snapshot<T>(
    conn: &mut mysql_async::Conn,
    result: Result<T>,
    run_id: Option<&str>,
) -> Result<T> {
    if result.is_err() {
        let _ = trace_mysql_operation(run_id, "read_snapshot_rollback", || async {
            conn.query_drop("ROLLBACK").await.map_err(Into::into)
        })
        .await;
    } else {
        trace_mysql_operation(run_id, "read_snapshot_commit", || async {
            conn.query_drop("COMMIT").await.map_err(Into::into)
        })
        .await?;
    }
    result
}

async fn read_entity_rows(
    conn: &mut mysql_async::Conn,
    entity: SyncEntityType,
    canonical: Option<&str>,
) -> Result<Vec<crate::RemoteRecord>> {
    let (table, keys, columns) = entity_spec(entity);
    let select = columns
        .iter()
        .map(|c| format!("`{c}`"))
        .collect::<Vec<_>>()
        .join(",");
    let (where_sql, params) = if let Some(canonical) = canonical {
        let values = if keys.len() == 1 {
            vec![canonical.to_string()]
        } else {
            let (left, right) = crate::decode_relation_key(canonical)
                .map_err(|error| anyhow!("invalid remote relation key: {error}"))?;
            vec![left, right]
        };
        let mut named = std::collections::HashMap::new();
        let clauses = keys
            .iter()
            .map(|key| format!("`{key}` = :{key}"))
            .collect::<Vec<_>>();
        for (key, value) in keys.iter().zip(values) {
            named.insert(
                (*key).as_bytes().to_vec(),
                MySqlValue::Bytes(value.into_bytes()),
            );
        }
        (
            format!(" WHERE {}", clauses.join(" AND ")),
            mysql_async::Params::Named(named),
        )
    } else {
        (String::new(), mysql_async::Params::Empty)
    };
    let rows = conn
        .exec::<mysql_async::Row, _, _>(
            format!("SELECT {select} FROM `{table}`{where_sql}"),
            params,
        )
        .await?;
    decode_entity_rows(entity, rows)
}

fn decode_entity_rows(
    entity: SyncEntityType,
    rows: Vec<mysql_async::Row>,
) -> Result<Vec<crate::RemoteRecord>> {
    let (_, _, columns) = entity_spec(entity);
    let mut records = Vec::new();
    for (batch_index, row) in rows.into_iter().enumerate() {
        let mut payload = serde_json::Map::new();
        for (index, column) in columns.iter().enumerate() {
            let value = row
                .get::<MySqlValue, _>(index)
                .ok_or_else(|| anyhow!("missing remote column {column}"))?;
            let value = if *column == "bibtex_data" {
                match value {
                    MySqlValue::NULL => JsonValue::Null,
                    MySqlValue::Bytes(bytes) => JsonValue::String(String::from_utf8(bytes)?),
                    _ => return Err(anyhow!("invalid remote bibtex_data column")),
                }
            } else {
                mysql_json(value)
            };
            payload.insert((*column).to_string(), value);
        }
        if entity == SyncEntityType::Literature {
            crate::sync_download::validate_bibtex_value(&payload["bibtex_data"]).map_err(
                |reason| anyhow!("invalid_remote_record reason={reason} field=bibtex_data"),
            )?;
        }
        let entity_type = entity;
        let canonical_payload = if entity_type == crate::SyncEntityType::Annotation {
            let (_, canon_json) = crate::sync_download::normalize_annotation_payload(
                &JsonValue::Object(payload),
                batch_index,
            )?;
            canon_json
        } else {
            JsonValue::Object(payload)
        };
        records.push(crate::RemoteRecord {
            entity_type,
            version: canonical_payload
                .get("version")
                .and_then(JsonValue::as_i64)
                .filter(|version| *version > 0)
                .ok_or_else(|| anyhow!("invalid remote record version"))?,
            payload: canonical_payload,
        });
    }
    Ok(records)
}

fn mysql_json(value: MySqlValue) -> JsonValue {
    match value {
        MySqlValue::NULL => JsonValue::Null,
        MySqlValue::Int(v) => JsonValue::from(v),
        MySqlValue::UInt(v) => JsonValue::from(v),
        MySqlValue::Float(v) => JsonValue::from(v),
        MySqlValue::Double(v) => JsonValue::from(v),
        MySqlValue::Bytes(v) => String::from_utf8(v)
            .map(JsonValue::String)
            .unwrap_or(JsonValue::Null),
        MySqlValue::Date(y, m, d, h, min, s, mic) => JsonValue::String(format!(
            "{y:04}-{m:02}-{d:02} {h:02}:{min:02}:{s:02}.{mic:06}"
        )),
        MySqlValue::Time(_, d, h, m, s, mic) => {
            JsonValue::String(format!("{d} {h:02}:{m:02}:{s:02}.{mic:06}"))
        }
    }
}

fn normalized_payload(payload: &SyncEntityPayload) -> JsonValue {
    normalized_fields(payload.entity_type(), payload.value())
}

fn normalized_fields(entity: SyncEntityType, mut value: JsonValue) -> JsonValue {
    if let JsonValue::Object(ref mut fields) = value {
        let rename = match entity {
            SyncEntityType::Literature | SyncEntityType::FeedItem => Some("literature_type"),
            _ => None,
        };
        let target = if matches!(
            entity,
            SyncEntityType::Literature | SyncEntityType::FeedItem
        ) {
            "type"
        } else {
            ""
        };
        if let Some(source) = rename
            && let Some(item) = fields.remove(source)
        {
            fields.insert(target.to_string(), item);
        }
        if matches!(entity, SyncEntityType::Literature) {
            let publication_id = fields
                .remove("publication")
                .and_then(|publication| publication.get("id").cloned())
                .unwrap_or(JsonValue::Null);
            fields.insert("publication_id".to_string(), publication_id);
            if let Some(value @ JsonValue::Object(_)) = fields.get_mut("bibtex_data") {
                *value = JsonValue::String(value.to_string());
            }
        }
    }
    value
}

fn next_remote_version(expected_version: i32) -> Result<i32> {
    expected_version
        .checked_add(1)
        .ok_or_else(|| anyhow!("remote version overflow"))
}

pub(super) fn validate_fields(value: &JsonValue, columns: &[&str]) -> Result<()> {
    if let Some(field) = crate::sync_download::invalid_uuid_field(value) {
        anyhow::bail!("invalid_remote_record reason=invalid_uuid field={field}");
    }
    for column in columns {
        if value.get(*column).is_none() {
            return Err(anyhow!("sync payload is missing required field: {column}"));
        }
    }
    if columns.contains(&"bibtex_data") {
        crate::sync_download::validate_bibtex_value(
            value.get("bibtex_data").unwrap_or(&JsonValue::Null),
        )
        .map_err(|reason| anyhow!("invalid_remote_record reason={reason} field=bibtex_data"))?;
    }
    if columns.contains(&"rect_x") {
        let kind = value["kind"]
            .as_str()
            .ok_or_else(|| anyhow!("annotation kind must be a string"))?;
        match kind {
            "Highlight" | "Underline" => {
                if ["rect_x", "rect_y", "rect_w", "rect_h"]
                    .iter()
                    .any(|field| !value[*field].is_null())
                {
                    return Err(anyhow!(
                        "non-rectangle annotation has rectangle coordinates"
                    ));
                }
            }
            "Rectangle" => {
                if ["rect_x", "rect_y", "rect_w", "rect_h"]
                    .iter()
                    .any(|field| !value[*field].is_number())
                {
                    return Err(anyhow!("rectangle annotation is missing coordinates"));
                }
            }
            _ => return Err(anyhow!("unknown annotation kind: {kind}")),
        }
    }
    Ok(())
}

pub(super) fn mysql_value(value: Option<&JsonValue>) -> MySqlValue {
    match value {
        None | Some(JsonValue::Null) => MySqlValue::NULL,
        Some(JsonValue::Bool(value)) => MySqlValue::Int(i64::from(*value)),
        Some(JsonValue::Number(value)) if value.as_i64().is_some() => {
            MySqlValue::Int(value.as_i64().unwrap())
        }
        Some(JsonValue::Number(value)) if value.as_u64().is_some() => {
            MySqlValue::UInt(value.as_u64().unwrap())
        }
        Some(JsonValue::Number(value)) => MySqlValue::Double(value.as_f64().unwrap()),
        Some(JsonValue::String(value)) => MySqlValue::Bytes(value.as_bytes().to_vec()),
        Some(value) => MySqlValue::Bytes(value.to_string().into_bytes()),
    }
}

fn typed_params(value: &JsonValue, columns: &[&str], version: i32) -> Params {
    let mut params = std::collections::HashMap::new();
    for column in columns {
        params.insert(
            (*column).as_bytes().to_vec(),
            if *column == "version" {
                MySqlValue::Int(i64::from(version))
            } else {
                mysql_value(value.get(*column))
            },
        );
    }
    Params::Named(params)
}

#[cfg(test)]
mod tests {
    use super::{
        MySqlValue, RemoteAnnotationPayload, SyncEntityType, entity_spec, mysql_error_category,
        mysql_value, next_remote_version, normalized_fields, validate_fields,
    };
    use models::{Annotation, AnnotationColor, AnnotationKind};
    use serde_json::Value as JsonValue;

    #[test]
    fn mysql_errors_are_classified_without_exposing_text() {
        assert_eq!(
            mysql_error_category(&anyhow::anyhow!("Query is not read-only for secret-entity")),
            "read_only"
        );
    }

    #[test]
    fn all_entity_types_have_restricted_table_and_key_mapping() {
        let entities = [
            SyncEntityType::Literature,
            SyncEntityType::Publication,
            SyncEntityType::Author,
            SyncEntityType::LiteratureAuthor,
            SyncEntityType::Folder,
            SyncEntityType::LiteratureFolder,
            SyncEntityType::Tag,
            SyncEntityType::LiteratureTag,
            SyncEntityType::Attachment,
            SyncEntityType::Feed,
            SyncEntityType::FeedItem,
            SyncEntityType::Citation,
            SyncEntityType::Annotation,
            SyncEntityType::LiteratureNote,
        ];
        assert_eq!(entities.len(), 14);
        assert!(entities.iter().all(|entity| !entity.as_str().is_empty()));
        assert_eq!(
            SyncEntityType::Citation.key_columns(),
            &["source_id", "target_id"]
        );
    }

    #[test]
    fn composite_keys_are_explicit() {
        assert_eq!(
            SyncEntityType::Citation.key_columns(),
            &["source_id", "target_id"]
        );
        assert_eq!(
            SyncEntityType::LiteratureTag.key_columns(),
            &["literature_id", "tag_id"]
        );
    }

    #[test]
    fn remote_version_is_derived_from_expected_version() {
        assert_eq!(next_remote_version(0).unwrap(), 1);
        assert_eq!(next_remote_version(7).unwrap(), 8);
        assert!(next_remote_version(i32::MAX).is_err());
    }

    #[test]
    fn typed_values_preserve_null_boolean_number_and_string() {
        assert_eq!(mysql_value(Some(&JsonValue::Null)), MySqlValue::NULL);
        assert_eq!(
            mysql_value(Some(&JsonValue::Bool(true))),
            MySqlValue::Int(1)
        );
        assert_eq!(mysql_value(Some(&JsonValue::from(7))), MySqlValue::Int(7));
        assert_eq!(
            mysql_value(Some(&JsonValue::from("null"))),
            MySqlValue::Bytes(b"null".to_vec())
        );
    }

    #[test]
    fn annotation_range_is_a_quoted_fixed_column() {
        let (_, _, columns) = entity_spec(SyncEntityType::Annotation);
        assert!(columns.contains(&"range"));
        let sql = format!("`{}`", columns.iter().find(|c| **c == "range").unwrap());
        assert_eq!(sql, "`range`");
    }

    #[test]
    fn every_entity_spec_has_all_required_normalized_fields() {
        let entities = [
            SyncEntityType::Literature,
            SyncEntityType::Publication,
            SyncEntityType::Author,
            SyncEntityType::LiteratureAuthor,
            SyncEntityType::Folder,
            SyncEntityType::LiteratureFolder,
            SyncEntityType::Tag,
            SyncEntityType::LiteratureTag,
            SyncEntityType::Attachment,
            SyncEntityType::Feed,
            SyncEntityType::FeedItem,
            SyncEntityType::Citation,
            SyncEntityType::Annotation,
            SyncEntityType::LiteratureNote,
        ];
        for entity in entities {
            let (_, _, columns) = entity_spec(entity);
            let mut object = serde_json::Map::new();
            for column in columns {
                object.insert((*column).to_string(), JsonValue::Null);
            }
            if matches!(
                entity,
                SyncEntityType::Literature | SyncEntityType::FeedItem
            ) {
                object.remove("type");
                object.insert(
                    "literature_type".into(),
                    JsonValue::String("article".into()),
                );
            }
            if entity == SyncEntityType::Annotation {
                object.insert("kind".into(), JsonValue::String("Highlight".into()));
            }
            if columns.contains(&"id") {
                object.insert(
                    "id".into(),
                    JsonValue::String(uuid::Uuid::new_v4().to_string()),
                );
            }
            if columns.contains(&"document_id") {
                object.insert(
                    "document_id".into(),
                    JsonValue::String(uuid::Uuid::new_v4().to_string()),
                );
            }
            let normalized = normalized_fields(entity, JsonValue::Object(object));
            validate_fields(&normalized, columns).unwrap();
        }
    }

    #[test]
    fn literature_publication_is_normalized_to_id_or_null() {
        let mut with_publication =
            serde_json::json!({"literature_type":"article", "publication":{"id":"pub-1"}});
        with_publication
            .as_object_mut()
            .unwrap()
            .insert("version".into(), 1.into());
        let normalized = normalized_fields(SyncEntityType::Literature, with_publication);
        assert_eq!(normalized["publication_id"], "pub-1");
        assert_eq!(normalized["type"], "article");
        let without_publication = normalized_fields(
            SyncEntityType::Literature,
            serde_json::json!({"literature_type":"article", "publication":null}),
        );
        assert_eq!(without_publication["publication_id"], JsonValue::Null);
    }

    #[test]
    fn annotation_dto_is_flat_and_preserves_rectangle_nullability() {
        let annotation = Annotation {
            id: uuid::Uuid::new_v4().to_string(),
            document_id: uuid::Uuid::new_v4().to_string(),
            page: 2,
            kind: AnnotationKind::Rectangle {
                x: 1.25,
                y: 2.5,
                w: 3.75,
                h: 4.0,
            },
            color: AnnotationColor::Blue,
            range: None,
            note: None,
            created_at: 1,
            updated_at: 2,
            version: 3,
            is_deleted: false,
            is_dirty: true,
        };
        let dto = RemoteAnnotationPayload::from(&annotation);
        let value = serde_json::to_value(dto).unwrap();
        assert_eq!(value["kind"], "Rectangle");
        assert_eq!(value["rect_x"], 1.25);
        assert!(value["range"].is_null());
        validate_fields(&value, entity_spec(SyncEntityType::Annotation).2).unwrap();
    }
}
