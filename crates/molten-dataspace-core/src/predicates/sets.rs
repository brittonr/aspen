//! Ref-set helpers the predicate validators share.

use alloc::collections::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(crate) fn is_canonical_ref(reference: &str) -> bool {
    molten_preserves_core::identity::validate_ref(reference).is_ok()
}

pub(crate) fn string_set(refs: &[String]) -> BTreeSet<&str> {
    refs.iter().map(String::as_str).collect()
}

pub(crate) fn is_subset(left: &BTreeSet<&str>, right: &BTreeSet<&str>) -> bool {
    left.iter().all(|item| right.contains(item))
}

pub(crate) fn has_set_intersection(left: &BTreeSet<&str>, right: &BTreeSet<&str>) -> bool {
    left.iter().any(|item| right.contains(item))
}

pub(crate) fn set_intersection<'a>(left: &BTreeSet<&'a str>, right: &BTreeSet<&'a str>) -> BTreeSet<&'a str> {
    left.iter().filter(|item| right.contains(*item)).copied().collect()
}

/// Whether any of `refs` is in `revoked_refs`.
pub(crate) fn has_revoked_intersection(revoked_refs: &BTreeSet<&str>, refs: &[String]) -> bool {
    refs.iter().any(|reference| revoked_refs.contains(reference.as_str()))
}

/// Diagnostic code emitted when a content reference is not canonical.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DiagnosticCode<'a>(pub(crate) &'a str);

/// `{record}-{field}-ref-noncanonical` per non-canonical ref, and
/// `{record}-{field}-refs-not-sorted- unique` when the refs are not strictly increasing.
pub(crate) fn validate_sorted_content_refs(
    refs: &[String],
    scope: molten_preserves_core::view::RecordField<'_>,
) -> Vec<String> {
    let label = scope.record;
    let field = scope.field;
    let mut diagnostics = Vec::with_capacity(refs.len().saturating_add(1));
    for reference in refs {
        if !is_canonical_ref(reference) {
            diagnostics.push(format!("{label}-{field}-ref-noncanonical"));
        }
    }
    let mut sorted_refs = refs.to_vec();
    sorted_refs.sort();
    sorted_refs.dedup();
    if sorted_refs != refs {
        diagnostics.push(format!("{label}-{field}-refs-not-sorted-unique"));
    }
    diagnostics
}

/// `diagnostic` when `reference` is not a canonical ref.
pub(crate) fn noncanonical_diagnostic(reference: &str, diagnostic: DiagnosticCode<'_>) -> Option<String> {
    (!is_canonical_ref(reference)).then(|| diagnostic.0.to_string())
}

/// Sorts and deduplicates the diagnostics a validator raised.
pub(crate) fn normalized(mut diagnostics: Vec<String>) -> Vec<String> {
    diagnostics.sort();
    diagnostics.dedup();
    diagnostics
}
