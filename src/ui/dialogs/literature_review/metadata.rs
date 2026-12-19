use super::fields::ComparisonField;
use i18n::Language;
use models::Literature;

/// Compare business values via `services::domains::comparison_fields`.
pub(super) fn fields(
    left: &Literature,
    right: &Literature,
    lang: Language,
) -> Vec<ComparisonField> {
    services::domains::comparison_fields(left, right, lang)
}

/// Apply only explicitly chosen fields; local identity and associations stay local.
pub(super) fn apply(
    left: &Literature,
    right: &Literature,
    fields: &[ComparisonField],
) -> Literature {
    services::domains::apply_comparison_fields(left, right, fields)
}

pub(super) fn apply_to(
    base: &Literature,
    left: &Literature,
    right: &Literature,
    fields: &[ComparisonField],
) -> Literature {
    services::domains::apply_comparison_fields_to(base, left, right, fields)
}
