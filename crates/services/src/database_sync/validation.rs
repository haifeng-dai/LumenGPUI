//! Permanent UUID, system record and complete snapshot reference validation.
use anyhow::{Context, Result, ensure};
use database::RemoteRecord;
use models::ids::{FEED_ALL, FEED_UNREAD, FOLDER_ALL, FOLDER_TRASH, FOLDER_UNCATEGORIZED};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

fn system_id(table: &str, id: &str, payload: &Value) -> Result<Option<&'static str>> {
    if table == "folders" {
        return Ok(match payload.get("folder_type").and_then(Value::as_str) {
            Some("all") => Some(FOLDER_ALL),
            Some("uncategorized") => Some(FOLDER_UNCATEGORIZED),
            Some("trash") => Some(FOLDER_TRASH),
            _ => {
                ensure!(
                    !matches!(id, FOLDER_ALL | FOLDER_UNCATEGORIZED | FOLDER_TRASH),
                    "System folder ID is used by a custom folder"
                );
                None
            }
        });
    }
    if table == "feeds" {
        let target = match id {
            FEED_ALL => Some(FEED_ALL),
            FEED_UNREAD => Some(FEED_UNREAD),
            _ => None,
        };
        if target.is_some() {
            ensure!(
                payload.get("url").is_none_or(Value::is_null),
                "System feed ID is used by a user subscription"
            );
        }
        return Ok(target);
    }
    Ok(None)
}

pub(super) fn validate_snapshot(records: &[RemoteRecord]) -> Result<()> {
    validate_graph(records)?;
    validate_rows(records)
}

pub(super) fn validate_rows(records: &[RemoteRecord]) -> Result<()> {
    for row in records {
        ensure!(
            database::sync_download::invalid_uuid_field(&row.payload).is_none(),
            "Invalid UUID record: table={}",
            row.entity_type.as_str()
        );
        if let Some(id) = row.payload.get("id").and_then(Value::as_str) {
            ensure!(
                system_id(row.entity_type.as_str(), id, &row.payload)?
                    .is_none_or(|fixed| fixed == id),
                "Invalid system record ID: table={}",
                row.entity_type.as_str()
            );
        }
    }
    Ok(())
}

fn validate_graph(records: &[RemoteRecord]) -> Result<()> {
    let mut ids: HashMap<&str, HashSet<&str>> = HashMap::new();
    for row in records
        .iter()
        .filter(|r| r.entity_type.key_columns() == ["id"])
    {
        let id = row.payload["id"].as_str().context("Missing row ID")?;
        ensure!(
            ids.entry(row.entity_type.as_str()).or_default().insert(id),
            "Duplicate business ID"
        );
    }
    let attachment_owners: HashMap<_, _> = records
        .iter()
        .filter(|r| r.entity_type == models::SyncEntityType::Attachment)
        .filter_map(|r| {
            Some((
                r.payload["id"].as_str()?,
                r.payload["literature_id"].as_str()?,
            ))
        })
        .collect();
    let refs = [
        ("publication_id", "publications"),
        ("literature_id", "literatures"),
        ("author_id", "authors"),
        ("folder_id", "folders"),
        ("tag_id", "tags"),
        ("feed_id", "feeds"),
        ("parent_id", "folders"),
        ("source_id", "literatures"),
        ("target_id", "literatures"),
    ];
    for row in records {
        for (field, target) in refs {
            if let Some(value) = row.payload.get(field).filter(|v| !v.is_null()) {
                let id = value.as_str().context("Invalid foreign key")?;
                ensure!(
                    ids.get(target).is_some_and(|set| set.contains(id)),
                    "Missing referenced record: table={}, field={field}, id={id}",
                    row.entity_type.as_str()
                );
            }
        }
        if row.entity_type == models::SyncEntityType::Annotation {
            let doc = row.payload["document_id"]
                .as_str()
                .context("Invalid annotation locator")?;
            if let Some((lit, att)) = doc.split_once("::") {
                ensure!(
                    ids.get("literatures").is_some_and(|s| s.contains(lit))
                        && ids.get("attachments").is_some_and(|s| s.contains(att)),
                    "Missing annotation document: {doc}"
                );
                ensure!(
                    attachment_owners.get(att).copied() == Some(lit),
                    "Annotation document ownership mismatch: {doc}"
                );
            } else {
                ensure!(
                    ids.get("literatures").is_some_and(|s| s.contains(doc))
                        || ids.get("attachments").is_some_and(|s| s.contains(doc)),
                    "Unknown annotation document: {doc}"
                );
            }
        }
    }
    Ok(())
}
