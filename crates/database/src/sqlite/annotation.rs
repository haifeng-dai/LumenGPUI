use super::Database;
use log::debug;
use models::{Annotation, AnnotationColor, AnnotationKind, TextRange};
use rusqlite::{Result, params};
use serde_json;

impl Database {
    /// Atomically reindex the annotations affected by a page deletion.
    /// `None` as the page marks an annotation whose entire selection vanished.
    pub fn reindex_pdf_annotations(
        &self,
        changes: &[(String, String, i32, Option<u16>, Option<TextRange>)],
    ) -> Result<()> {
        self.with_conn(|conn| {
            let transaction = conn.unchecked_transaction()?;
            for (id, document_id, version, page, range) in changes {
                let json = range.as_ref().map(serde_json::to_string).transpose()
                    .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
                let count = if let Some(page) = page {
                    transaction.execute("UPDATE annotations SET page = ?1, range = ?2, updated_at = ?3, version = version + 1, is_dirty = 1 WHERE id = ?4 AND document_id = ?5 AND version = ?6 AND is_deleted = 0",
                        params![page, json, chrono::Utc::now().timestamp(), id, document_id, version])?
                } else {
                    transaction.execute("UPDATE annotations SET is_deleted = 1, updated_at = ?1, version = version + 1, is_dirty = 1 WHERE id = ?2 AND document_id = ?3 AND version = ?4 AND is_deleted = 0",
                        params![chrono::Utc::now().timestamp(), id, document_id, version])?
                };
                if count != 1 { return Err(rusqlite::Error::QueryReturnedNoRows); }
            }
            transaction.commit()
        })
    }
    /// Update only one editable field when the annotation has not changed
    /// since it was read. The document identity prevents cross-file updates.
    pub fn update_annotation_field(
        &self,
        id: &str,
        document_id: &str,
        version: i32,
        field: &str,
        value: &str,
    ) -> Result<bool> {
        let sql = match field {
            "color"
                if [
                    "Yellow", "Red", "Green", "Blue", "Purple", "Magenta", "Orange", "Gray",
                ]
                .contains(&value) =>
            {
                "UPDATE annotations SET color = ?1, updated_at = ?2, version = version + 1, is_dirty = 1 WHERE id = ?3 AND document_id = ?4 AND version = ?5 AND is_deleted = 0"
            }
            "kind" if ["Highlight", "Underline"].contains(&value) => {
                "UPDATE annotations SET kind = ?1, updated_at = ?2, version = version + 1, is_dirty = 1 WHERE id = ?3 AND document_id = ?4 AND version = ?5 AND is_deleted = 0 AND kind IN ('Highlight', 'Underline')"
            }
            "note" => {
                "UPDATE annotations SET note = NULLIF(?1, ''), updated_at = ?2, version = version + 1, is_dirty = 1 WHERE id = ?3 AND document_id = ?4 AND version = ?5 AND is_deleted = 0"
            }
            "range" => {
                let range: TextRange = serde_json::from_str(value)
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
                if range.end_page.is_some_and(|ep| ep < range.start_page)
                    || (range.end_page.unwrap_or(range.start_page) == range.start_page
                        && range.start_char > range.end_char)
                {
                    return Err(rusqlite::Error::InvalidParameterName(
                        "invalid text range".to_owned(),
                    ));
                }
                let sql = "UPDATE annotations SET range = ?1, updated_at = ?2, version = version + 1, is_dirty = 1 WHERE id = ?3 AND document_id = ?4 AND version = ?5 AND is_deleted = 0 AND kind IN ('Highlight', 'Underline')";
                return self.with_conn(|conn| {
                    Ok(conn.execute(
                        sql,
                        params![
                            value,
                            chrono::Utc::now().timestamp(),
                            id,
                            document_id,
                            version
                        ],
                    )? == 1)
                });
            }
            "rect" => {
                let coords: Vec<f32> = serde_json::from_str(value)
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
                if coords.len() != 4
                    || !coords.iter().all(|v| v.is_finite())
                    || coords[2] <= 0.0
                    || coords[3] <= 0.0
                {
                    return Err(rusqlite::Error::InvalidParameterName(
                        "invalid rectangle coords".to_owned(),
                    ));
                }
                let sql = "UPDATE annotations SET rect_x = ?1, rect_y = ?2, rect_w = ?3, rect_h = ?4, updated_at = ?5, version = version + 1, is_dirty = 1 WHERE id = ?6 AND document_id = ?7 AND version = ?8 AND is_deleted = 0 AND kind = 'Rectangle'";
                return self.with_conn(|conn| {
                    Ok(conn.execute(
                        sql,
                        params![
                            coords[0],
                            coords[1],
                            coords[2],
                            coords[3],
                            chrono::Utc::now().timestamp(),
                            id,
                            document_id,
                            version
                        ],
                    )? == 1)
                });
            }
            _ => return Err(rusqlite::Error::InvalidParameterName(field.to_owned())),
        };
        self.with_conn(|conn| {
            Ok(conn.execute(
                sql,
                params![
                    value,
                    chrono::Utc::now().timestamp(),
                    id,
                    document_id,
                    version
                ],
            )? == 1)
        })
    }

    /// Soft-delete only the revision displayed by the reader.
    pub fn delete_annotation_if_version(
        &self,
        id: &str,
        document_id: &str,
        version: i32,
    ) -> Result<bool> {
        self.with_conn(|conn| Ok(conn.execute(
            "UPDATE annotations SET is_deleted = 1, is_dirty = 1, updated_at = ?1, version = version + 1 WHERE id = ?2 AND document_id = ?3 AND version = ?4 AND is_deleted = 0",
            params![chrono::Utc::now().timestamp(), id, document_id, version],
        )? == 1))
    }

    pub fn load_annotations(&self, document_id: &str) -> Result<Vec<Annotation>> {
        debug!("数据库: 正在加载注释 (document_id: {document_id})");
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, document_id, page, kind, color, range, note,
                        rect_x, rect_y, rect_w, rect_h,
                        created_at, updated_at, version, is_deleted, is_dirty
                 FROM annotations
                 WHERE document_id = ?1 AND is_deleted = 0",
            )?;

            let rows = stmt.query_map([document_id], |row| {
                let kind_str: String = row.get(3)?;
                let color_str: String = row.get(4)?;
                let range_str: Option<String> = row.get(5)?;

                let rect_x: Option<f32> = row.get(7)?;
                let rect_y: Option<f32> = row.get(8)?;
                let rect_w: Option<f32> = row.get(9)?;
                let rect_h: Option<f32> = row.get(10)?;

                let kind = match kind_str.as_str() {
                    "Highlight" => AnnotationKind::Highlight,
                    "Underline" => AnnotationKind::Underline,
                    "Rectangle" => AnnotationKind::Rectangle {
                        x: rect_x.unwrap_or(0.0),
                        y: rect_y.unwrap_or(0.0),
                        w: rect_w.unwrap_or(0.0),
                        h: rect_h.unwrap_or(0.0),
                    },
                    _ => AnnotationKind::Highlight, // Fallback
                };

                let color = match color_str.as_str() {
                    "Yellow" => AnnotationColor::Yellow,
                    "Red" => AnnotationColor::Red,
                    "Green" => AnnotationColor::Green,
                    "Blue" => AnnotationColor::Blue,
                    "Purple" => AnnotationColor::Purple,
                    "Magenta" => AnnotationColor::Magenta,
                    "Orange" => AnnotationColor::Orange,
                    "Gray" => AnnotationColor::Gray,
                    _ => AnnotationColor::Yellow,
                };

                let range: Option<TextRange> =
                    range_str.and_then(|s| serde_json::from_str(&s).ok());

                Ok(Annotation {
                    id: row.get(0)?,
                    document_id: row.get(1)?,
                    page: row.get(2)?,
                    kind,
                    color,
                    range,
                    note: row.get(6)?,
                    created_at: row.get(11)?,
                    updated_at: row.get(12)?,
                    version: row.get(13)?,
                    is_deleted: row.get::<_, i32>(14)? != 0,
                    is_dirty: row.get::<_, i32>(15)? != 0,
                })
            })?;

            let mut annotations = Vec::new();
            for ann in rows {
                annotations.push(ann?);
            }
            debug!(
                "数据库: 加载了 {} 条注释 (document_id: {document_id})",
                annotations.len()
            );
            Ok(annotations)
        })
    }

    pub fn save_annotation(&self, ann: &Annotation) -> Result<()> {
        debug!(
            "数据库: 保存注释 (ID: {}, document_id: {})",
            ann.id, ann.document_id
        );
        let kind_str = match ann.kind {
            AnnotationKind::Highlight => "Highlight",
            AnnotationKind::Underline => "Underline",
            AnnotationKind::Rectangle { .. } => "Rectangle",
        };

        let color_str = match ann.color {
            AnnotationColor::Yellow => "Yellow",
            AnnotationColor::Red => "Red",
            AnnotationColor::Green => "Green",
            AnnotationColor::Blue => "Blue",
            AnnotationColor::Purple => "Purple",
            AnnotationColor::Magenta => "Magenta",
            AnnotationColor::Orange => "Orange",
            AnnotationColor::Gray => "Gray",
        };

        let range_json = ann
            .range
            .as_ref()
            .and_then(|r| serde_json::to_string(r).ok());

        let (rx, ry, rw, rh) = match ann.kind {
            AnnotationKind::Rectangle { x, y, w, h } => (Some(x), Some(y), Some(w), Some(h)),
            _ => (None, None, None, None),
        };

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO annotations (
                    id, document_id, page, kind, color, range, note,
                    rect_x, rect_y, rect_w, rect_h,
                    created_at, updated_at, version, is_deleted, is_dirty
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16) ON CONFLICT(id) DO UPDATE SET document_id=excluded.document_id,page=excluded.page,kind=excluded.kind,color=excluded.color,range=excluded.range,note=excluded.note,rect_x=excluded.rect_x,rect_y=excluded.rect_y,rect_w=excluded.rect_w,rect_h=excluded.rect_h,updated_at=excluded.updated_at,version=annotations.version+1,is_deleted=excluded.is_deleted,is_dirty=1",
                params![
                    ann.id,
                    ann.document_id,
                    ann.page,
                    kind_str,
                    color_str,
                    range_json,
                    ann.note,
                    rx,
                    ry,
                    rw,
                    rh,
                    ann.created_at,
                    ann.updated_at,
                    ann.version,
                    if ann.is_deleted { 1 } else { 0 },
                    if ann.is_dirty { 1 } else { 0 },
                ],
            )?;
            Ok(())
        })
    }

    pub fn delete_annotation(&self, id: &str) -> Result<()> {
        debug!("数据库: 删除注释 (ID: {id})");
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE annotations SET is_deleted = 1, is_dirty = 1, updated_at = ?2, version = version + 1 WHERE id = ?1",
                params![id, chrono::Utc::now().timestamp()],
            )?;
            Ok(())
        })
    }

    // --- Sync Support ---

    pub fn get_dirty_annotations(&self) -> Result<Vec<Annotation>> {
        debug!("数据库: 正在获取待同步注释");
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, document_id, page, kind, color, range, note,
                        rect_x, rect_y, rect_w, rect_h,
                        created_at, updated_at, version, is_deleted, is_dirty
                 FROM annotations
                 WHERE is_dirty = 1",
            )?;

            let rows = stmt.query_map([], |row| {
                let kind_str: String = row.get(3)?;
                let color_str: String = row.get(4)?;
                let range_str: Option<String> = row.get(5)?;

                let rect_x: Option<f32> = row.get(7)?;
                let rect_y: Option<f32> = row.get(8)?;
                let rect_w: Option<f32> = row.get(9)?;
                let rect_h: Option<f32> = row.get(10)?;

                let kind = match kind_str.as_str() {
                    "Highlight" => AnnotationKind::Highlight,
                    "Underline" => AnnotationKind::Underline,
                    "Rectangle" => AnnotationKind::Rectangle {
                        x: rect_x.unwrap_or(0.0),
                        y: rect_y.unwrap_or(0.0),
                        w: rect_w.unwrap_or(0.0),
                        h: rect_h.unwrap_or(0.0),
                    },
                    _ => AnnotationKind::Highlight,
                };

                let color = match color_str.as_str() {
                    "Yellow" => AnnotationColor::Yellow,
                    "Red" => AnnotationColor::Red,
                    "Green" => AnnotationColor::Green,
                    "Blue" => AnnotationColor::Blue,
                    "Purple" => AnnotationColor::Purple,
                    "Magenta" => AnnotationColor::Magenta,
                    "Orange" => AnnotationColor::Orange,
                    "Gray" => AnnotationColor::Gray,
                    _ => AnnotationColor::Yellow,
                };

                let range: Option<TextRange> =
                    range_str.and_then(|s| serde_json::from_str(&s).ok());

                Ok(Annotation {
                    id: row.get(0)?,
                    document_id: row.get(1)?,
                    page: row.get(2)?,
                    kind,
                    color,
                    range,
                    note: row.get(6)?,
                    created_at: row.get(11)?,
                    updated_at: row.get(12)?,
                    version: row.get(13)?,
                    is_deleted: row.get::<_, i32>(14)? != 0,
                    is_dirty: row.get::<_, i32>(15)? != 0,
                })
            })?;

            let mut annotations = Vec::new();
            for ann in rows {
                annotations.push(ann?);
            }
            debug!("数据库: 获取到 {} 条待同步注释", annotations.len());
            Ok(annotations)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_reindex_is_atomic_when_a_version_changed() {
        let db = Database::new(":memory:").unwrap();
        let make = |id: &str| Annotation {
            id: id.into(),
            document_id: "doc".into(),
            page: 2,
            kind: AnnotationKind::Highlight,
            color: AnnotationColor::Yellow,
            range: Some(TextRange {
                start_page: 2,
                start_char: 0,
                end_page: None,
                end_char: 3,
            }),
            note: None,
            created_at: 1,
            updated_at: 1,
            version: 1,
            is_deleted: false,
            is_dirty: false,
        };
        db.save_annotation(&make("first")).unwrap();
        db.save_annotation(&make("second")).unwrap();
        let new_range = TextRange {
            start_page: 1,
            start_char: 0,
            end_page: None,
            end_char: 3,
        };
        let changes = vec![
            (
                "first".into(),
                "doc".into(),
                1,
                Some(1),
                Some(new_range.clone()),
            ),
            ("second".into(), "doc".into(), 2, Some(1), Some(new_range)),
        ];
        assert!(db.reindex_pdf_annotations(&changes).is_err());
        let rows = db.load_annotations("doc").unwrap();
        assert!(rows.iter().all(|row| row.page == 2 && row.version == 1));
    }

    #[test]
    fn delete_requires_matching_document_and_version_and_creates_sync_tombstone() {
        let db = Database::new(":memory:").unwrap();
        let annotation = Annotation {
            id: "delete-me".into(),
            document_id: "work::file".into(),
            page: 0,
            kind: AnnotationKind::Underline,
            color: AnnotationColor::Blue,
            range: Some(TextRange {
                start_page: 0,
                start_char: 2,
                end_page: Some(1),
                end_char: 7,
            }),
            note: Some("note".into()),
            created_at: 10,
            updated_at: 10,
            version: 3,
            is_deleted: false,
            is_dirty: false,
        };
        db.save_annotation(&annotation).unwrap();
        assert!(
            !db.delete_annotation_if_version("delete-me", "work::other", 3)
                .unwrap()
        );
        assert!(
            !db.delete_annotation_if_version("delete-me", "work::file", 2)
                .unwrap()
        );
        assert_eq!(db.load_annotations("work::file").unwrap().len(), 1);
        assert!(
            db.delete_annotation_if_version("delete-me", "work::file", 3)
                .unwrap()
        );
        assert!(
            !db.delete_annotation_if_version("delete-me", "work::file", 4)
                .unwrap()
        );
        assert!(db.load_annotations("work::file").unwrap().is_empty());
        let dirty = db.get_dirty_annotations().unwrap();
        assert_eq!(dirty.len(), 1);
        assert!(dirty[0].is_deleted && dirty[0].is_dirty);
        assert_eq!(dirty[0].version, 4);
        assert_eq!(dirty[0].note.as_deref(), Some("note"));
        assert_eq!(dirty[0].range.as_ref().unwrap().end_page, Some(1));
    }

    #[test]
    fn field_edits_preserve_other_fields_and_reject_stale_or_wrong_document() {
        let db = Database::new(":memory:").unwrap();
        let annotation = Annotation {
            id: "a".into(),
            document_id: "work::file".into(),
            page: 0,
            kind: AnnotationKind::Highlight,
            color: AnnotationColor::Yellow,
            range: Some(TextRange {
                start_page: 0,
                start_char: 2,
                end_page: None,
                end_char: 7,
            }),
            note: Some("existing".into()),
            created_at: 10,
            updated_at: 10,
            version: 1,
            is_deleted: false,
            is_dirty: false,
        };
        db.save_annotation(&annotation).unwrap();
        assert!(
            !db.update_annotation_field("a", "work::other", 1, "color", "Red")
                .unwrap()
        );
        assert!(
            db.update_annotation_field("a", "work::file", 1, "color", "Red")
                .unwrap()
        );
        assert!(
            !db.update_annotation_field("a", "work::file", 1, "note", "stale")
                .unwrap()
        );
        let updated = db.load_annotations("work::file").unwrap().remove(0);
        assert_eq!(updated.color, AnnotationColor::Red);
        assert_eq!(updated.kind, AnnotationKind::Highlight);
        assert_eq!(updated.note.as_deref(), Some("existing"));
        assert_eq!(updated.range.unwrap().start_char, 2);
        assert_eq!(updated.version, 2);
        assert!(updated.is_dirty);
        assert!(
            db.update_annotation_field("a", "work::file", 2, "kind", "Underline")
                .unwrap()
        );
        assert!(
            db.update_annotation_field("a", "work::file", 3, "note", "updated")
                .unwrap()
        );
        assert!(
            db.update_annotation_field("a", "work::file", 4, "note", "")
                .unwrap()
        );
        let updated = db.load_annotations("work::file").unwrap().remove(0);
        assert_eq!(updated.kind, AnnotationKind::Underline);
        assert_eq!(updated.note, None);
        assert!(
            db.update_annotation_field("a", "work::file", 5, "color", "invalid")
                .is_err()
        );
        db.delete_annotation("a").unwrap();
        assert!(
            !db.update_annotation_field("a", "work::file", 6, "kind", "Highlight")
                .unwrap()
        );

        // Rectangle coordinates update
        let rect_ann = Annotation {
            id: "rect1".into(),
            document_id: "work::file".into(),
            page: 0,
            kind: AnnotationKind::Rectangle {
                x: 0.1,
                y: 0.1,
                w: 0.2,
                h: 0.2,
            },
            color: AnnotationColor::Yellow,
            range: None,
            note: None,
            created_at: 10,
            updated_at: 10,
            version: 1,
            is_deleted: false,
            is_dirty: false,
        };
        db.save_annotation(&rect_ann).unwrap();
        assert!(
            db.update_annotation_field("rect1", "work::file", 1, "rect", "[0.2, 0.3, 0.4, 0.5]")
                .unwrap()
        );
        let updated = db
            .load_annotations("work::file")
            .unwrap()
            .into_iter()
            .find(|a| a.id == "rect1")
            .unwrap();
        assert_eq!(
            updated.kind,
            AnnotationKind::Rectangle {
                x: 0.2,
                y: 0.3,
                w: 0.4,
                h: 0.5
            }
        );
        assert_eq!(updated.version, 2);

        // Highlight range update
        let hl_ann = Annotation {
            id: "hl1".into(),
            document_id: "work::file".into(),
            page: 0,
            kind: AnnotationKind::Highlight,
            color: AnnotationColor::Green,
            range: Some(TextRange {
                start_page: 0,
                start_char: 5,
                end_page: None,
                end_char: 15,
            }),
            note: None,
            created_at: 10,
            updated_at: 10,
            version: 1,
            is_deleted: false,
            is_dirty: false,
        };
        db.save_annotation(&hl_ann).unwrap();
        assert!(
            db.update_annotation_field(
                "hl1",
                "work::file",
                1,
                "range",
                r#"{"start_page":0,"start_char":3,"end_page":null,"end_char":18}"#
            )
            .unwrap()
        );
        let updated_hl = db
            .load_annotations("work::file")
            .unwrap()
            .into_iter()
            .find(|a| a.id == "hl1")
            .unwrap();
        assert_eq!(
            updated_hl.range,
            Some(TextRange {
                start_page: 0,
                start_char: 3,
                end_page: None,
                end_char: 18
            })
        );
        assert_eq!(updated_hl.version, 2);
    }
}
