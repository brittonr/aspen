use super::*;

pub(super) const fn lbl(text: &str) -> molten_preserves_shell::FieldLabel<'_> {
    molten_preserves_shell::FieldLabel(text)
}

#[derive(Clone, Copy)]
pub(super) struct ScopedNameKey<'a> {
    pub(super) scope: &'a str,
    pub(super) name: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct StrIndexEntry<'a> {
    pub(super) index_name: &'a str,
    pub(super) indexed_ref: &'a str,
    pub(super) artifact_ref: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct CountLimit {
    pub(super) count: usize,
    pub(super) maximum: usize,
}

#[derive(Clone, Copy)]
pub(super) struct SumLimit {
    pub(super) left: usize,
    pub(super) right: usize,
    pub(super) maximum: usize,
}

pub(super) fn validate_kind(kind: &str) -> Result<()> {
    validate_non_empty(kind, molten_preserves_shell::FieldLabel("artifact kind"))?;
    if kind.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_') {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!(
            "artifact kind {kind} must use lowercase ascii, digits, '-' or '_'"
        )))
    }
}

pub(super) fn validate_pointer_kind(kind: &str) -> Result<()> {
    molten_preserves_shell::require_allowed_value(
        kind,
        &["name", "alias", "tag", "channel"],
        molten_preserves_shell::FieldLabel("artifact pointer kind"),
    )
}

pub(super) fn validate_non_empty(value: &str, field: molten_preserves_shell::FieldLabel<'_>) -> Result<()> {
    molten_preserves_shell::validate_non_empty(value, field)
}

// r[impl molten.runtime_spine.canonical_content_refs.migration]
pub(super) fn validate_ref(value_ref: &str, field: molten_preserves_shell::FieldLabel<'_>) -> Result<()> {
    molten_preserves_shell::validate_content_ref_styled(
        value_ref,
        field,
        molten_preserves_shell::ContentRefErrorStyle::MustBeCanonicalBlake3,
    )
}

pub(super) fn validate_refs(refs: &[String], field: &str) -> Result<()> {
    ensure_count_at_most(
        CountLimit {
            count: refs.len(),
            maximum: MAX_ARTIFACT_REF_LIST,
        },
        field,
    )?;
    for value_ref in refs {
        validate_ref(value_ref, molten_preserves_shell::FieldLabel(field))?;
    }
    Ok(())
}

pub(super) fn ensure_count_at_most(limit: CountLimit, label: &str) -> Result<()> {
    if limit.count > limit.maximum {
        Err(Failure::invalid_harness(format!("{label} count {} exceeds maximum {}", limit.count, limit.maximum)))
    } else {
        Ok(())
    }
}

pub(super) fn checked_count_sum(limit: SumLimit, label: &str) -> Result<usize> {
    let total = limit
        .left
        .checked_add(limit.right)
        .ok_or_else(|| Failure::invalid_harness(format!("{label} count overflow")))?;
    ensure_count_at_most(
        CountLimit {
            count: total,
            maximum: limit.maximum,
        },
        label,
    )?;
    Ok(total)
}

pub(super) fn push_bounded<T>(
    values: &mut impl molten_preserves_core::bounded::VecSink<T>,
    value: T,
    maximum: usize,
    label: &str,
) -> Result<()> {
    molten_preserves_shell::push_bounded(values, value, maximum, label)
}

pub(super) fn extend_cloned_bounded<T: Clone>(
    values: &mut impl molten_preserves_core::bounded::VecSink<T>,
    incoming: &[T],
    maximum: usize,
    label: &str,
) -> Result<()> {
    let final_count = checked_count_sum(
        SumLimit {
            left: values.item_count(),
            right: incoming.len(),
            maximum,
        },
        label,
    )?;
    values.reserve_items(final_count.saturating_sub(values.item_count()));
    values.extend_cloned_items(incoming);
    Ok(())
}

pub(super) fn extend_bounded<T>(
    values: &mut impl molten_preserves_core::bounded::VecSink<T>,
    incoming: Vec<T>,
    maximum: usize,
    label: &str,
) -> Result<()> {
    let final_count = checked_count_sum(
        SumLimit {
            left: values.item_count(),
            right: incoming.len(),
            maximum,
        },
        label,
    )?;
    values.reserve_items(final_count.saturating_sub(values.item_count()));
    for item in incoming {
        values.push_item(item);
    }
    Ok(())
}

pub(super) fn index_error(error: impl std::fmt::Display) -> Failure {
    Failure::invalid_harness(format!("artifact registry redb index error: {error}"))
}
