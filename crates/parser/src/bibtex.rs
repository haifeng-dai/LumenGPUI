use biblatex::RawBibliography;
use models::{Author, BibtexData, BibtexEditor};

pub(crate) fn fingerprint(value: &str) -> String {
    let mut first = 0xcbf29ce484222325_u64;
    let mut second = 0x84222325cbf29ce4_u64;
    for byte in value.bytes() {
        first = (first ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        second = (second ^ u64::from(byte.rotate_left(3))).wrapping_mul(0x100000001b3);
    }
    format!("{first:016x}{second:016x}")
}

pub(crate) fn authors_fingerprint(authors: &[Author]) -> String {
    let value = authors
        .iter()
        .flat_map(|author| {
            [
                author.first_name.as_str(),
                author.middle_name.as_deref().unwrap_or_default(),
                author.last_name.as_str(),
            ]
        })
        .map(|part| format!("{}:{part}", part.len()))
        .collect::<Vec<_>>()
        .join("|");
    fingerprint(&value)
}

pub(crate) fn editors_fingerprint(editors: &[BibtexEditor]) -> String {
    let mut parts = Vec::new();
    for editor in editors {
        match editor {
            BibtexEditor::Person {
                family,
                given,
                middle,
                prefix,
                suffix,
                ..
            } => parts.push(format!(
                "P{}:{}|{}:{}|{}:{}|{}:{}|{}:{}",
                family.len(),
                family,
                given.as_deref().unwrap_or_default().len(),
                given.as_deref().unwrap_or_default(),
                middle.as_deref().unwrap_or_default().len(),
                middle.as_deref().unwrap_or_default(),
                prefix.as_deref().unwrap_or_default().len(),
                prefix.as_deref().unwrap_or_default(),
                suffix.as_deref().unwrap_or_default().len(),
                suffix.as_deref().unwrap_or_default(),
            )),
            BibtexEditor::Organization { name, .. } => {
                parts.push(format!("O{}:{name}", name.len()));
            }
            BibtexEditor::Unresolved { source } => {
                parts.push(format!("U{}:{source}", source.len()));
            }
        }
    }
    fingerprint(&parts.join("|"))
}

pub(crate) fn preserved_expression<'a>(
    data: Option<&'a BibtexData>,
    field: &str,
    value: &str,
) -> Option<&'a str> {
    let expression = data?
        .source
        .as_ref()?
        .expressions
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(field))?
        .1;
    (expression.valid
        && expression.dependencies.is_empty()
        && expression.value_fingerprint == fingerprint(value)
        && safe_value_expression(&expression.expression))
    .then_some(expression.expression.as_str())
}

pub(crate) fn safe_value_expression(expression: &str) -> bool {
    const MAX_PRESERVED_EXPRESSION_BYTES: usize = 256 * 1024;
    if expression.len() > MAX_PRESERVED_EXPRESSION_BYTES {
        return false;
    }
    let wrapped = format!("@misc{{codex, value={expression}}}");
    RawBibliography::parse(&wrapped).is_ok_and(|bibliography| {
        bibliography.abbreviations.is_empty()
            && bibliography.preamble.is_empty()
            && bibliography.entries.len() == 1
            && bibliography.entries[0].v.key.v == "codex"
            && bibliography.entries[0].v.fields.len() == 1
            && bibliography.entries[0].v.fields[0]
                .key
                .v
                .eq_ignore_ascii_case("value")
    })
}

pub(crate) fn month_name(month: i32) -> Option<&'static str> {
    [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ]
    .get(usize::try_from(month.checked_sub(1)?).ok()?)
    .copied()
}
