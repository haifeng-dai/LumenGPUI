use i18n::{I18nKey, t};

/// Present model and database payloads in the same form, without changing conflict decisions.
pub(super) fn conflict_display_fields(
    value: serde_json::Value,
) -> serde_json::Map<String, serde_json::Value> {
    use serde_json::Value;
    let mut fields = value.as_object().cloned().unwrap_or_default();
    if let Some(kind) = fields.remove("literature_type") {
        fields.insert("type".into(), kind);
    }
    if let Some(publication) = fields.remove("publication") {
        fields.insert(
            "publication_id".into(),
            publication.get("id").cloned().unwrap_or(Value::Null),
        );
    }
    if let Some(data) = fields.remove("bibtex_data") {
        let data = match data {
            Value::String(text) => serde_json::from_str(&text).unwrap_or(Value::String(text)),
            other => other,
        };
        if let Value::Object(data) = data {
            for (key, value) in data {
                if matches!(key.as_str(), "fields" | "unknown_fields") {
                    if let Value::Object(entries) = value {
                        for (name, value) in entries {
                            fields.insert(format!("bibtex.{key}.{name}"), value);
                        }
                    }
                } else {
                    fields.insert(format!("bibtex.{key}"), value);
                }
            }
        } else if !data.is_null() {
            fields.insert("bibtex_data".into(), data);
        }
    }
    for field in ["attachments", "tags", "folder_ids"]
        .into_iter()
        .chain(models::sync::ATTACHMENT_LOCAL_FIELDS)
    {
        fields.remove(field);
    }
    for field in [
        "version",
        "synced_version",
        "is_dirty",
        "created_at",
        "updated_at",
        "added_at",
        "id",
    ] {
        fields.remove(field);
    }
    for (key, value) in &mut fields {
        if matches!(
            key.as_str(),
            "authors"
                | "type"
                | "range"
                | "kind"
                | "reading_status"
                | "color"
                | "folder_type"
                | "feed_type"
                | "publication_type"
        ) && let Some(encoded) = value.as_str()
            && let Ok(decoded) = serde_json::from_str::<Value>(encoded)
        {
            *value = decoded;
        }
        if let Some(text) = value.as_str() {
            let lower = text.to_ascii_lowercase();
            let normalized = match key.as_str() {
                "type" => {
                    models::LiteratureType::from_str(&lower).map(|kind| kind.as_str().to_owned())
                }
                "publication_type"
                    if matches!(lower.as_str(), "journal" | "conference" | "book") =>
                {
                    Some(lower)
                }
                "feed_type" if matches!(lower.as_str(), "journal" | "conference" | "rss") => {
                    Some(lower)
                }
                "folder_type"
                    if matches!(lower.as_str(), "all" | "custom" | "uncategorized" | "trash") =>
                {
                    Some(lower)
                }
                "reading_status" => match lower.as_str() {
                    "unread" => Some("Unread".into()),
                    "toread" => Some("ToRead".into()),
                    "reading" => Some("Reading".into()),
                    "read" => Some("Read".into()),
                    _ => None,
                },
                _ => None,
            };
            if let Some(normalized) = normalized {
                *value = Value::String(normalized);
            }
        }
        if key == "authors"
            && let Some(authors) = value.as_array()
        {
            *value = Value::Array(authors.iter().map(|author| {
                serde_json::json!({"first_name":author.get("first_name"),"middle_name":author.get("middle_name"),"last_name":author.get("last_name")})
            }).collect());
        }
        if key.starts_with("is_")
            && let Some(number) = value.as_i64()
        {
            *value = Value::Bool(number != 0);
        }
    }
    fields
}

fn conflict_display_value(value: &serde_json::Value, lang: i18n::Language) -> String {
    use serde_json::Value;
    match value {
        Value::Null => String::new(),
        Value::Bool(value) => t(
            if *value {
                I18nKey::SyncYes
            } else {
                I18nKey::SyncNo
            },
            lang,
        )
        .into(),
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .map(|item| {
                if let Some(author) = item.as_object() {
                    ["first_name", "middle_name", "last_name"]
                        .into_iter()
                        .filter_map(|key| author.get(key).and_then(Value::as_str))
                        .collect::<Vec<_>>()
                        .join(" ")
                } else {
                    conflict_display_value(item, lang)
                }
            })
            .collect::<Vec<_>>()
            .join("; "),
        Value::Object(fields) => fields
            .iter()
            .map(|(_, value)| conflict_display_value(value, lang))
            .collect::<Vec<_>>()
            .join(", "),
        _ => value.to_string(),
    }
}

pub(super) fn conflict_field_value(
    field: &str,
    value: &serde_json::Value,
    lang: i18n::Language,
) -> String {
    use i18n::LiteratureTypeExt;
    if field.starts_with("bibtex.") && (value.is_object() || value.is_array()) {
        return serde_json::to_string(value).unwrap_or_default();
    }
    if field == "type"
        && let Ok(kind) = serde_json::from_value::<models::LiteratureType>(value.clone())
    {
        return t(kind.i18n_key(), lang).into();
    }
    if field == "kind"
        && let Some(kind) = value.as_str()
    {
        let key = match kind {
            "Highlight" => Some(I18nKey::Highlight),
            "Underline" => Some(I18nKey::Underline),
            "Rectangle" => Some(I18nKey::RectangleAnnotation),
            _ => None,
        };
        if let Some(key) = key {
            return t(key, lang).into();
        }
    }
    if field == "reading_status"
        && let Some(status) = value.as_str()
    {
        let key = match status {
            "Unread" => Some(I18nKey::Unread),
            "ToRead" => Some(I18nKey::SyncToRead),
            "Reading" => Some(I18nKey::StatusReading),
            "Read" => Some(I18nKey::StatusRead),
            _ => None,
        };
        if let Some(key) = key {
            return t(key, lang).into();
        }
    }
    if field == "color"
        && let Ok(color) = serde_json::from_value::<models::AnnotationColor>(value.clone())
    {
        return color.to_hex().into();
    }
    if let Some(value) = value.as_str() {
        let key = match (field, value.to_ascii_lowercase().as_str()) {
            ("publication_type" | "feed_type", "journal") => Some(I18nKey::Journal),
            ("publication_type" | "feed_type", "conference") => Some(I18nKey::ReviewConference),
            ("publication_type", "book") => Some(I18nKey::TypeBook),
            ("folder_type", "custom") => Some(I18nKey::ReviewCustomFolder),
            ("folder_type", "all") => Some(I18nKey::AllLiterature),
            ("folder_type", "uncategorized") => Some(I18nKey::Uncategorized),
            ("folder_type", "trash") => Some(I18nKey::Trash),
            _ => None,
        };
        if let Some(key) = key {
            return t(key, lang).to_string();
        }
        if field == "feed_type" && value.eq_ignore_ascii_case("rss") {
            return "RSS".into();
        }
    }
    conflict_display_value(value, lang)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bibtex_string_and_object_have_identical_conflict_fields() {
        let bibtex = serde_json::json!({
            "entry_type": "inproceedings",
            "fields": {"note": "note"},
            "unknown_fields": {"custom": {"value": "kept"}},
            "editors": [{"Organization": {"name": "Example", "source": null}}]
        });
        let object = conflict_display_fields(serde_json::json!({"bibtex_data": bibtex}));
        let text = conflict_display_fields(serde_json::json!({"bibtex_data": bibtex.to_string()}));
        assert_eq!(object, text);
        assert_eq!(object["bibtex.fields.note"], "note");
        assert_eq!(object["bibtex.unknown_fields.custom"]["value"], "kept");
    }
}
