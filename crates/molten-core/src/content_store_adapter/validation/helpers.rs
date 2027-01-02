use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn validate_partition(
    manifest: &ContentManifestDescriptor,
    state: &ContentPartialState,
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) {
    let manifest_refs = manifest.chunks.iter().map(|chunk| chunk.chunk_ref.as_str()).collect::<Vec<_>>();
    let state_refs = state
        .verified_chunk_refs
        .iter()
        .chain(&state.missing_chunk_refs)
        .map(String::as_str)
        .collect::<Vec<_>>();
    if state_refs != manifest_refs {
        issues.push_item(ContentIssue::PartialStateMismatch);
    }
}

pub(super) fn validate_positive_bounds(
    bounds: &ContentResourceBounds,
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) {
    for (name, value) in [
        ("max-total-bytes", bounds.max_total_bytes),
        ("max-chunk-bytes", bounds.max_chunk_bytes),
        ("max-range-bytes", bounds.max_range_bytes),
        ("max-queued-bytes", bounds.max_queued_bytes),
        ("max-memory-bytes", bounds.max_memory_bytes),
        ("max-deadline-ticks", bounds.max_deadline_ticks),
    ] {
        if value == 0 {
            issues.push_item(ContentIssue::ZeroBound(name));
        }
    }
    validate_positive_counts(bounds, issues);
}

fn validate_positive_counts(
    bounds: &ContentResourceBounds,
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) {
    for (name, value) in [
        ("max-chunk-count", bounds.max_chunk_count),
        ("max-concurrent-operations", bounds.max_concurrent_operations),
        ("max-events", bounds.max_events),
        ("max-status-entries", bounds.max_status_entries),
    ] {
        if value == 0 {
            issues.push_item(ContentIssue::ZeroBound(name));
        }
    }
}

pub(super) fn validate_sorted_unique_capabilities(
    values: &[ContentCapability],
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) {
    if values.is_empty() || values.windows(CONTENT_ADJACENT_PAIR_WIDTH).any(|pair| pair[0] >= pair[1]) {
        issues.push_item(ContentIssue::DuplicateValue("content-capabilities"));
    }
}

pub(super) fn validate_sorted_unique_tokens(
    field: &'static str,
    values: &[String],
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) {
    if values.is_empty() || values.windows(CONTENT_ADJACENT_PAIR_WIDTH).any(|pair| pair[0] >= pair[1]) {
        issues.push_item(ContentIssue::DuplicateValue(field));
    }
    for value in values {
        validate_token(crate::shared::FieldTag(field), value, issues);
    }
}

pub(crate) fn validate_ref_list(
    field: &'static str,
    values: &[String],
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) {
    if values.windows(CONTENT_ADJACENT_PAIR_WIDTH).any(|pair| pair[0] >= pair[1]) {
        issues.push_item(ContentIssue::DuplicateValue(field));
    }
    for value in values {
        validate_ref(crate::shared::FieldTag(field), value, issues);
    }
}

pub(crate) fn validate_ref(
    field: crate::shared::FieldTag,
    value: &str,
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) {
    if !crate::fabric::valid_blake3_ref(value) {
        issues.push_item(ContentIssue::MalformedRef(field.0));
    }
}

pub(super) fn validate_token(
    field: crate::shared::FieldTag,
    value: &str,
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) {
    if value.is_empty() {
        issues.push_item(ContentIssue::EmptyField(field.0));
        return;
    }
    if !value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':' | b'/'))
    {
        issues.push_item(ContentIssue::MalformedToken(field.0));
    }
}
