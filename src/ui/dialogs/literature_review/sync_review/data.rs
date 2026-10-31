use super::super::fields::ComparisonField;
use super::format::{conflict_display_fields, conflict_field_value};
use i18n::{I18nKey, Language, t};
use models::{
    file_sync::AttachmentFileConflict,
    sync::{RemoteRecord, SyncConflictConfirmation, SyncEntityType},
};
use serde_json::{Map, Value};
use services::app::SyncConflictReferences;
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum ItemKey {
    Database(String, String),
    File(String, String, String),
}

impl ItemKey {
    pub fn id(&self) -> String {
        match self {
            Self::Database(entity, id) => format!("db-{entity}-{id}"),
            Self::File(id, target, reason) => format!("file-{id}-{target}-{reason}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum GroupKey {
    Literature(String),
    Standalone(ItemKey),
}

impl GroupKey {
    pub fn id(&self) -> String {
        match self {
            Self::Literature(id) => format!("literature-{id}"),
            Self::Standalone(key) => key.id(),
        }
    }
}

#[derive(Clone)]
pub(super) enum Entry {
    Database(SyncConflictConfirmation),
    File(AttachmentFileConflict),
}

impl Entry {
    pub fn key(&self) -> ItemKey {
        match self {
            Self::Database(c) => {
                ItemKey::Database(c.conflict.entity_type.clone(), c.conflict.entity_id.clone())
            }
            Self::File(c) => ItemKey::File(
                c.attachment_id.clone(),
                c.target_fingerprint.clone(),
                c.reason.clone(),
            ),
        }
    }

    pub fn same_content(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Database(a), Self::Database(b)) => {
                a.local_record == b.local_record
                    && a.conflict.entity_type == b.conflict.entity_type
                    && a.conflict.entity_id == b.conflict.entity_id
                    && a.conflict.local_record == b.conflict.local_record
                    && a.conflict.remote_record == b.conflict.remote_record
                    && a.conflict.remote_version == b.conflict.remote_version
            }
            (Self::File(a), Self::File(b)) => {
                self.key() == other.key()
                    && a.object_key == b.object_key
                    && a.remote_version == b.remote_version
                    && a.local_sha256 == b.local_sha256
            }
            _ => false,
        }
    }
}

pub(super) struct Item {
    pub entry: Entry,
    pub key: ItemKey,
    pub group: GroupKey,
    pub title: String,
    pub kind: I18nKey,
    pub fields: Vec<ComparisonField>,
    pub choice: Option<bool>,
    pub problem: Option<I18nKey>,
    pub action_error: Option<String>,
    pub details: bool,
    pub file_record: Option<models::Attachment>,
}

fn object(text: &str) -> Option<Value> {
    serde_json::from_str::<Value>(text)
        .ok()
        .filter(Value::is_object)
}

fn checked_object(text: &str, key: &ItemKey, side: &str) -> Option<Value> {
    match serde_json::from_str::<Value>(text) {
        Ok(value) if value.is_object() => Some(value),
        Ok(_) => {
            log::error!("Conflict review key={key:?} side={side}: expected JSON object");
            None
        }
        Err(error) => {
            log::error!("Conflict review key={key:?} side={side}: {error}");
            None
        }
    }
}

fn string(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_owned)
}

/// Presentation grouping only. Shared records have no unique literature owner.
pub(super) fn owner(confirmation: &SyncConflictConfirmation) -> Option<String> {
    let local = object(confirmation.local_record.as_deref()?)?;
    let remote = object(&confirmation.conflict.remote_record)?;
    let get = |row: &Value| match confirmation.conflict.entity_type.as_str() {
        "literatures" => string(row, "id"),
        "literature_notes" | "attachments" | "literature_authors" | "literature_tags"
        | "literature_folders" => string(row, "literature_id"),
        "literature_citations" => string(row, "source_id"),
        "annotations" => string(row, "document_id")
            .and_then(|id| id.split_once("::").map(|(lit, _)| lit.to_owned())),
        _ => None,
    };
    let a = get(&local)?;
    let b = get(&remote)?;
    (a == b && uuid::Uuid::parse_str(&a).is_ok()).then_some(a)
}

pub(super) fn reference_ids(entries: &[Entry]) -> (Vec<String>, Vec<String>) {
    let mut literature = BTreeSet::new();
    let mut attachments = BTreeSet::new();
    for entry in entries {
        match entry {
            Entry::Database(c) => {
                if let Some(id) = owner(c) {
                    literature.insert(id);
                }
            }
            Entry::File(c) => {
                attachments.insert(c.attachment_id.clone());
            }
        }
    }
    (
        literature.into_iter().collect(),
        attachments.into_iter().collect(),
    )
}

pub(super) fn kind(entity: &str) -> I18nKey {
    match entity {
        "authors" | "literature_authors" => I18nKey::Authors,
        "publications" => I18nKey::Publication,
        "folders" | "literature_folders" => I18nKey::Folders,
        "tags" | "literature_tags" => I18nKey::Tags,
        "attachments" => I18nKey::Attachment,
        "literature_notes" => I18nKey::Notes,
        "annotations" => I18nKey::ReviewAnnotations,
        "literature_citations" => I18nKey::References,
        "feeds" | "feed_items" => I18nKey::Subscription,
        _ => I18nKey::SyncMetadataTab,
    }
}

fn field_label(
    field: &str,
    lang: Language,
    publication_type: Option<&models::PublicationType>,
) -> String {
    if let Some(name) = field.strip_prefix("bibtex.") {
        return format!("BibTeX: {name}");
    }
    if field == "arxiv_id" {
        return "arXiv".to_string();
    }
    let key = match field {
        "title" => I18nKey::Title,
        "authors" => I18nKey::Authors,
        "year" => I18nKey::Year,
        "month" => I18nKey::Month,
        "day" => I18nKey::Day,
        "type" | "folder_type" | "feed_type" | "publication_type" | "kind" => I18nKey::Type,
        "publication_id" => I18nKey::Publication,
        "doi" => I18nKey::Doi,
        "abstract_text" => I18nKey::Abstract,
        "publisher" => I18nKey::Publisher,
        "url" => I18nKey::Url,
        "volume" => I18nKey::Volume,
        "issue" => I18nKey::Issue,
        "pages" => I18nKey::Pages,
        "abbreviation" => i18n::literature_type::publication_abbreviation_key(publication_type),
        "ccf_rank" => I18nKey::ReviewCCFRank,
        "jcr_rank" => I18nKey::ReviewJCRRank,
        "cas_rank" => I18nKey::ReviewCASRank,
        "name" => I18nKey::SyncFieldName,
        "is_read" => I18nKey::SyncFieldRead,
        "is_added_to_library" => I18nKey::SyncFieldAdded,
        "is_deleted" => I18nKey::SyncFieldDeleted,
        "file_size" => I18nKey::SyncFieldSize,
        "file_name" => I18nKey::Attachment,
        "is_main" => I18nKey::MainFile,
        "sort_order" => I18nKey::SyncFieldOrder,
        "published_at" | "last_updated_at" => I18nKey::SyncFieldDate,
        "update_interval" => I18nKey::SyncFieldInterval,
        "content" | "note" => I18nKey::Notes,
        "color" => I18nKey::SyncFieldColor,
        "rating" => I18nKey::SyncFieldRating,
        "reading_status" => I18nKey::SyncReadingStatus,
        "geometry" => I18nKey::SyncFieldGeometry,
        key if key.ends_with("_id") => I18nKey::SyncFieldReference,
        _ => I18nKey::SyncFieldOther,
    };
    t(key, lang).to_string()
}

fn display_fields(value: Value, entity: &str) -> Map<String, Value> {
    let mut fields = conflict_display_fields(value);
    if entity == "authors" {
        let author: Map<_, _> = ["first_name", "middle_name", "last_name"]
            .into_iter()
            .filter_map(|key| fields.remove(key).map(|value| (key.to_string(), value)))
            .collect();
        if !author.is_empty() {
            fields.insert("authors".into(), Value::Array(vec![Value::Object(author)]));
        }
    }
    if entity == "annotations" {
        let geometry: Map<_, _> = ["page", "range", "rect_x", "rect_y", "rect_w", "rect_h"]
            .into_iter()
            .filter_map(|key| fields.remove(key).map(|value| (key.to_string(), value)))
            .collect();
        if !geometry.is_empty() {
            fields.insert("geometry".into(), Value::Object(geometry));
        }
    }
    fields
}

pub(super) fn build(entry: Entry, references: &SyncConflictReferences, lang: Language) -> Item {
    let key = entry.key();
    let mut item = Item {
        key: key.clone(),
        group: GroupKey::Standalone(key),
        entry,
        title: String::new(),
        kind: I18nKey::SyncConflicts,
        fields: Vec::new(),
        choice: None,
        problem: None,
        action_error: None,
        details: false,
        file_record: None,
    };
    match &item.entry {
        Entry::Database(c) => {
            let entity = &c.conflict.entity_type;
            item.kind = kind(entity);
            let local = c
                .local_record
                .as_deref()
                .and_then(|text| checked_object(text, &item.key, "local"));
            let remote = checked_object(&c.conflict.remote_record, &item.key, "remote");
            item.title = local
                .as_ref()
                .and_then(|v| string(v, "title").or_else(|| string(v, "name")))
                .unwrap_or_else(|| c.conflict.entity_id.clone());
            if entity == "authors"
                && let Some(local) = &local
            {
                item.title = ["first_name", "middle_name", "last_name"]
                    .into_iter()
                    .filter_map(|key| local.get(key).and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join(" ");
            }
            if let Some(id) = owner(c) {
                item.group = GroupKey::Literature(id);
            }
            if c.local_record.is_none() {
                item.problem = Some(I18nKey::SyncLocalUnavailable);
                return item;
            }
            let (Some(local), Some(remote)) = (local, remote) else {
                item.problem = Some(I18nKey::ReviewInvalidRecord);
                return item;
            };
            let Some(entity_type) = SyncEntityType::ALL
                .into_iter()
                .find(|e| e.as_str() == entity)
            else {
                log::error!("Conflict review key={:?}: unknown entity type", item.key);
                item.problem = Some(I18nKey::ReviewInvalidRecord);
                return item;
            };
            if [&local, &remote].into_iter().any(|payload| {
                RemoteRecord {
                    entity_type,
                    version: 0,
                    payload: payload.clone(),
                }
                .canonical_key()
                .as_deref()
                    != Some(c.conflict.entity_id.as_str())
            }) {
                log::error!(
                    "Conflict review key={:?}: record identity mismatch",
                    item.key
                );
                item.problem = Some(I18nKey::ReviewInvalidRecord);
                return item;
            }
            let local = display_fields(local, entity);
            let remote = display_fields(remote, entity);
            let publication_type = if entity == "publications" {
                let parse = |fields: &Map<String, Value>| {
                    fields
                        .get("publication_type")
                        .and_then(Value::as_str)
                        .and_then(|value| value.parse::<models::PublicationType>().ok())
                };
                let (a, b) = (parse(&local), parse(&remote));
                if a == b { a } else { None }
            } else {
                None
            };
            let keys: BTreeSet<_> = local.keys().chain(remote.keys()).cloned().collect();
            item.fields = keys
                .into_iter()
                .map(|key| {
                    let (a, b) = (
                        local.get(&key).unwrap_or(&Value::Null),
                        remote.get(&key).unwrap_or(&Value::Null),
                    );
                    let display = |value: &Value| {
                        if key == "geometry" {
                            t(I18nKey::ReviewUnavailable, lang).to_string()
                        } else {
                            conflict_field_value(&key, value, lang)
                        }
                    };
                    ComparisonField {
                        label: if entity == "publications" && key == "name" {
                            t(
                                i18n::literature_type::publication_name_key(
                                    publication_type.as_ref(),
                                ),
                                lang,
                            )
                            .to_owned()
                        } else {
                            field_label(&key, lang, publication_type.as_ref())
                        },
                        left: display(a),
                        right: display(b),
                        different: a != b,
                        choice: None,
                        key,
                    }
                })
                .collect();
        }
        Entry::File(c) => {
            item.kind = I18nKey::Attachment;
            item.file_record = references.attachments.get(&c.attachment_id).cloned();
            item.title = references
                .attachments
                .get(&c.attachment_id)
                .map(|a| a.file_name.clone())
                .unwrap_or_else(|| c.attachment_id.clone());
            if let Some(attachment) = references.attachments.get(&c.attachment_id) {
                item.group = GroupKey::Literature(attachment.literature_id.clone());
            } else {
                item.problem = Some(I18nKey::SyncLocalUnavailable);
            }
            item.fields = vec![ComparisonField {
                key: "file-content".into(),
                label: t(I18nKey::Attachment, lang).to_string(),
                left: item
                    .file_record
                    .as_ref()
                    .map(|a| a.file_name.clone())
                    .unwrap_or_else(|| t(I18nKey::SyncLocalUnavailable, lang).to_string()),
                right: t(I18nKey::ReviewUnavailable, lang).to_string(),
                different: true,
                choice: None,
            }];
        }
    }
    item
}

pub(super) fn group_title(item: &Item, references: &SyncConflictReferences) -> String {
    match &item.group {
        GroupKey::Literature(id) => references.literature_titles.get(id).cloned().unwrap_or_else(|| {
            if matches!(&item.entry, Entry::Database(c) if c.conflict.entity_type == "literatures") {
                item.title.clone()
            } else { String::new() }
        }),
        GroupKey::Standalone(_) => item.title.clone(),
    }
}

impl Item {
    pub fn retain_state(&mut self, old: &Self) {
        self.details = old.details;
        self.action_error = old.action_error.clone();
        if old.entry.same_content(&self.entry)
            && old.file_record == self.file_record
            && self.problem.is_none()
        {
            self.set_choice(old.choice);
        }
    }

    pub fn set_choice(&mut self, choice: Option<bool>) {
        self.choice = choice;
        for field in &mut self.fields {
            field.choice = choice;
        }
    }

    pub fn legacy(&self) -> bool {
        matches!(&self.entry, Entry::File(c) if c.target_fingerprint.starts_with("legacy:"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use models::{create_attachment, sync::SyncConflict};
    use serde_json::json;

    fn confirmation(
        entity: &str,
        id: &str,
        local: Value,
        remote: Value,
    ) -> SyncConflictConfirmation {
        SyncConflictConfirmation {
            local_record: Some(local.to_string()),
            conflict: SyncConflict {
                entity_type: entity.into(),
                entity_id: id.into(),
                local_record: "historical local data".into(),
                remote_record: remote.to_string(),
                remote_version: 4,
                detected_at: 1,
            },
        }
    }

    #[test]
    fn groups_owned_records_and_files_but_never_shared_or_moved_records() {
        let lit = uuid::Uuid::new_v4().to_string();
        let other = uuid::Uuid::new_v4().to_string();
        let id = uuid::Uuid::new_v4().to_string();
        let c = confirmation(
            "literature_notes",
            &id,
            json!({"id":id,"literature_id":lit,"title":"Local note"}),
            json!({"id":id,"literature_id":lit,"title":"Remote note"}),
        );
        assert_eq!(owner(&c), Some(lit.clone()));
        let mut moved = c.clone();
        moved.conflict.remote_record =
            json!({"id":id,"literature_id":other,"title":"Remote note"}).to_string();
        assert_eq!(owner(&moved), None);
        let shared = confirmation(
            "authors",
            &id,
            json!({"id":id,"first_name":"A"}),
            json!({"id":id,"first_name":"B"}),
        );
        assert_eq!(owner(&shared), None);
        let mut refs = SyncConflictReferences::default();
        refs.literature_titles
            .insert(lit.clone(), "Local literature title".into());
        refs.attachments.insert(
            id.clone(),
            create_attachment(
                id.clone(),
                lit.clone(),
                String::new(),
                "Local.pdf".into(),
                12,
            ),
        );
        let file = AttachmentFileConflict {
            attachment_id: id,
            target_fingerprint: "target".into(),
            object_key: "objects/v1/file".into(),
            remote_version: "etag".into(),
            local_sha256: "hash".into(),
            reason: "file_conflict".into(),
            created_at: 1,
        };
        let note = build(Entry::Database(c), &refs, Language::En);
        let file = build(Entry::File(file), &refs, Language::En);
        assert_eq!(note.group, file.group);
        assert_eq!(group_title(&note, &refs), "Local literature title");
        assert!(matches!(
            build(Entry::Database(shared), &refs, Language::En).group,
            GroupKey::Standalone(_)
        ));
        assert!(matches!(
            build(Entry::Database(moved), &refs, Language::En).group,
            GroupKey::Standalone(_)
        ));
    }

    #[test]
    fn invalid_or_missing_rows_stay_visible_and_never_gain_a_default_source() {
        let id = uuid::Uuid::new_v4().to_string();
        let base = confirmation(
            "literatures",
            &id,
            json!({"id":id,"title":"Current local"}),
            json!({"id":id,"title":"Remote"}),
        );
        for remote in ["null", "[]", "invalid JSON"] {
            let mut c = base.clone();
            c.conflict.remote_record = remote.into();
            let item = build(
                Entry::Database(c),
                &SyncConflictReferences::default(),
                Language::En,
            );
            assert!(item.problem.is_some());
            assert_eq!(item.choice, None);
            assert_eq!(item.title, "Current local");
        }
        let mut missing = base.clone();
        missing.local_record = None;
        let item = build(
            Entry::Database(missing),
            &SyncConflictReferences::default(),
            Language::En,
        );
        assert!(item.problem.is_some());
        assert_ne!(item.title, "Remote");
        assert!(matches!(item.group, GroupKey::Standalone(_)));
        let mut wrong = base;
        wrong.conflict.remote_record = json!({"id":"different","title":"Wrong record"}).to_string();
        assert!(
            build(
                Entry::Database(wrong),
                &SyncConflictReferences::default(),
                Language::En
            )
            .problem
            .is_some()
        );
    }

    #[test]
    fn normalization_ignores_local_columns_and_versions_but_shows_business_differences() {
        let id = uuid::Uuid::new_v4().to_string();
        let c = confirmation(
            "attachments",
            &id,
            json!({"id":id,"file_name":"A.pdf","version":20,"is_dirty":1,"synced_version":2,"is_deleted":0,"file_path":"/device/a","hash":"a","etag":"e"}),
            json!({"id":id,"file_name":"B.pdf","version":4,"is_deleted":false,"file_path":"/other/device","hash":null,"etag":null}),
        );
        let mut item = build(
            Entry::Database(c),
            &SyncConflictReferences::default(),
            Language::En,
        );
        assert!(item.problem.is_none());
        assert_eq!(item.choice, None);
        let differences: Vec<_> = item
            .fields
            .iter()
            .filter(|f| f.different)
            .map(|f| f.key.as_str())
            .collect();
        assert_eq!(differences, vec!["file_name"]);
        item.set_choice(Some(true));
        assert!(item.fields.iter().all(|f| f.choice == Some(true)));
    }

    #[test]
    fn refreshed_records_clear_stale_choices_but_detection_time_alone_does_not() {
        let id = uuid::Uuid::new_v4().to_string();
        let base = confirmation(
            "literatures",
            &id,
            json!({"id":id,"title":"Local","version":5}),
            json!({"id":id,"title":"Remote"}),
        );
        let refs = SyncConflictReferences::default();
        let mut old = build(Entry::Database(base.clone()), &refs, Language::En);
        old.set_choice(Some(true));
        let mut timestamp = base.clone();
        timestamp.conflict.detected_at += 10;
        let mut fresh = build(Entry::Database(timestamp), &refs, Language::En);
        fresh.retain_state(&old);
        assert_eq!(fresh.choice, Some(true));
        let mut changed = base;
        changed.local_record =
            Some(json!({"id":id,"title":"Edited after display","version":6}).to_string());
        let mut fresh = build(Entry::Database(changed), &refs, Language::En);
        fresh.retain_state(&old);
        assert_eq!(fresh.choice, None);
    }

    #[test]
    fn file_metadata_changes_invalidate_choice_and_unknown_remote_size_is_not_zero() {
        let lit = uuid::Uuid::new_v4().to_string();
        let id = uuid::Uuid::new_v4().to_string();
        let mut refs = SyncConflictReferences::default();
        refs.attachments.insert(
            id.clone(),
            create_attachment(id.clone(), lit, String::new(), "Old.pdf".into(), 42),
        );
        let c = AttachmentFileConflict {
            attachment_id: id.clone(),
            target_fingerprint: "target".into(),
            object_key: format!("objects/v1/{id}"),
            remote_version: "version".into(),
            local_sha256: "hash".into(),
            reason: "unknown_divergence".into(),
            created_at: 1,
        };
        let mut old = build(Entry::File(c.clone()), &refs, Language::En);
        old.set_choice(Some(true));
        assert_eq!(
            old.fields[0].right,
            t(I18nKey::ReviewUnavailable, Language::En)
        );
        refs.attachments.get_mut(&id).unwrap().file_name = "New.pdf".into();
        let mut fresh = build(Entry::File(c.clone()), &refs, Language::En);
        fresh.retain_state(&old);
        assert_eq!(fresh.choice, None);
        let mut legacy = c;
        legacy.target_fingerprint = "legacy:old".into();
        assert!(build(Entry::File(legacy), &refs, Language::En).legacy());
    }

    #[test]
    fn annotation_geometry_is_an_explicit_placeholder_and_text_stays_comparable() {
        let lit = uuid::Uuid::new_v4().to_string();
        let id = uuid::Uuid::new_v4().to_string();
        let c = confirmation(
            "annotations",
            &id,
            json!({"id":id,"document_id":format!("{lit}::pdf"),"note":"Local text","page":0,"rect_x":1}),
            json!({"id":id,"document_id":format!("{lit}::pdf"),"note":"Remote text","page":1,"rect_x":2}),
        );
        let item = build(
            Entry::Database(c),
            &SyncConflictReferences::default(),
            Language::En,
        );
        assert_eq!(item.group, GroupKey::Literature(lit));
        assert!(item.fields.iter().any(|f| f.key == "note" && f.different));
        let position = item.fields.iter().find(|f| f.key == "geometry").unwrap();
        assert!(position.different);
        assert_eq!(position.left, t(I18nKey::ReviewUnavailable, Language::En));
    }
}

#[cfg(test)]
mod normalization_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn model_and_sql_shapes_compare_business_values_instead_of_technical_metadata() {
        let id = uuid::Uuid::new_v4().to_string();
        let publication = uuid::Uuid::new_v4().to_string();
        let local = json!({"id":id,"title":"Current local title","literature_type":"article",
            "publication":{"id":publication,"name":"Local name"},
            "authors":[{"id":"local-author","first_name":"A","last_name":"B","version":2}],
            "attachments":[],"tags":["local-tag"],"folder_ids":["local-folder"],"is_deleted":0,"version":12});
        let remote = json!({"id":id,"title":"Current local title","type":"\"article\"","publication_id":publication,
            "authors":"[{\"id\":\"other-author-id\",\"first_name\":\"A\",\"last_name\":\"B\"}]",
            "is_deleted":false,"version":4});
        let c = SyncConflictConfirmation {
            local_record: Some(local.to_string()),
            conflict: models::sync::SyncConflict {
                entity_type: "literatures".into(),
                entity_id: id,
                local_record: "historical title must not be shown".into(),
                remote_record: remote.to_string(),
                remote_version: 4,
                detected_at: 1,
            },
        };
        let item = build(
            Entry::Database(c),
            &SyncConflictReferences::default(),
            Language::En,
        );
        assert!(item.problem.is_none());
        assert!(item.fields.iter().all(|field| !field.different));
        assert_eq!(item.title, "Current local title");
        assert_eq!(item.choice, None);
    }
}
