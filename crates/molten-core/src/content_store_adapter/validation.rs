mod helpers;

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(crate) fn validate_ref(
    field: crate::shared::FieldTag,
    value: &str,
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) {
    helpers::validate_ref(field, value, issues);
}

pub(crate) fn validate_ref_list(
    field: &'static str,
    values: &[String],
    issues: &mut impl crate::accumulate::VecSink<ContentIssue>,
) {
    helpers::validate_ref_list(field, values, issues);
}

// r[impl molten.content_store_adapter.port_contract]
// r[impl molten.content_store_adapter.streaming_bounds]
pub fn validate_content_profile(profile: &ContentAdapterProfile) -> Vec<ContentIssue> {
    let mut issues = Vec::new();
    if profile.schema != CONTENT_ADAPTER_PROFILE_SCHEMA {
        issues.push(ContentIssue::SchemaMismatch("content-adapter-profile"));
    }
    helpers::validate_token(crate::shared::FieldTag("content-profile-id"), &profile.profile_id, &mut issues);
    validate_ref(crate::shared::FieldTag("content-profile-ref"), &profile.profile_ref, &mut issues);
    helpers::validate_positive_bounds(&profile.bounds, &mut issues);
    helpers::validate_sorted_unique_capabilities(&profile.capabilities, &mut issues);
    helpers::validate_sorted_unique_tokens("supported-transforms", &profile.supported_transforms, &mut issues);
    validate_ref_list("content-profile-evidence-ref", &profile.evidence_refs, &mut issues);
    issues.reserve(REQUIRED_CONTENT_NON_CLAIMS.len());
    for required in REQUIRED_CONTENT_NON_CLAIMS {
        if !profile.non_claims.contains(&required) {
            issues.push(ContentIssue::MissingNonClaim(required.as_str()));
        }
    }
    if profile.non_claims.len() != REQUIRED_CONTENT_NON_CLAIMS.len() {
        issues.push(ContentIssue::DuplicateValue("content-profile-non-claims"));
    }
    debug_assert!(!issues.is_empty() || profile.schema == CONTENT_ADAPTER_PROFILE_SCHEMA);
    debug_assert!(!issues.is_empty() || profile.non_claims.len() == REQUIRED_CONTENT_NON_CLAIMS.len());
    issues
}

// r[impl molten.content_store_adapter.identity_boundary]
pub fn validate_manifest_descriptor(manifest: &ContentManifestDescriptor) -> Vec<ContentIssue> {
    let mut issues = Vec::new();
    validate_ref(crate::shared::FieldTag("content-manifest-ref"), &manifest.manifest_ref, &mut issues);
    helpers::validate_token(crate::shared::FieldTag("content-chunker"), &manifest.chunker, &mut issues);
    validate_ref(crate::shared::FieldTag("content-metadata-ref"), &manifest.metadata_ref, &mut issues);
    if manifest.total_length_bytes == 0 {
        issues.push(ContentIssue::ZeroBound("content-total-length"));
    }
    if manifest.chunk_size_bytes == 0 {
        issues.push(ContentIssue::ZeroBound("content-chunk-size"));
    }
    if manifest.chunks.is_empty() {
        issues.push(ContentIssue::ZeroBound("content-chunk-count"));
    }
    validate_ref_list("content-policy-ref", &manifest.policy_refs, &mut issues);
    validate_ref_list("content-evidence-ref", &manifest.evidence_refs, &mut issues);
    let mut total = 0_u64;
    issues.reserve(manifest.chunks.len());
    for (expected_position, chunk) in manifest.chunks.iter().enumerate() {
        validate_ref(crate::shared::FieldTag("content-chunk-ref"), &chunk.chunk_ref, &mut issues);
        helpers::validate_token(crate::shared::FieldTag("content-chunk-transform"), &chunk.transform, &mut issues);
        if chunk.length_bytes == 0 {
            issues.push(ContentIssue::ZeroBound("content-chunk-length"));
        }
        if chunk.position != expected_position {
            issues.push(ContentIssue::ReorderedChunk(chunk.chunk_ref.clone()));
        }
        match total.checked_add(chunk.length_bytes) {
            Some(next) => total = next,
            None => issues.push(ContentIssue::ArithmeticOverflow),
        }
    }
    if total != manifest.total_length_bytes {
        issues.push(ContentIssue::ManifestMismatch);
    }
    debug_assert!(!issues.is_empty() || total == manifest.total_length_bytes);
    debug_assert!(!issues.is_empty() || !manifest.chunks.is_empty());
    issues
}

pub fn validate_partial_state(
    profile: &ContentAdapterProfile,
    manifest: &ContentManifestDescriptor,
    state: &ContentPartialState,
) -> Vec<ContentIssue> {
    let mut issues = Vec::new();
    if state.schema != CONTENT_PARTIAL_STATE_SCHEMA {
        issues.push(ContentIssue::SchemaMismatch("content-partial-state"));
    }
    for (field, reference) in [
        ("partial-operation-ref", state.operation_ref.as_str()),
        ("partial-manifest-ref", state.manifest_ref.as_str()),
        ("partial-profile-ref", state.profile_ref.as_str()),
    ] {
        validate_ref(crate::shared::FieldTag(field), reference, &mut issues);
    }
    if state.profile_ref != profile.profile_ref {
        issues.push(ContentIssue::ProfileMismatch);
    }
    if state.manifest_ref != manifest.manifest_ref {
        issues.push(ContentIssue::ManifestMismatch);
    }
    if state.generation == 0 {
        issues.push(ContentIssue::ZeroBound("partial-generation"));
    }
    if state.event_count > profile.bounds.max_events {
        issues.push(ContentIssue::EventLimitExceeded);
    }
    if state.verified_bytes > profile.bounds.max_total_bytes || state.verified_bytes > manifest.total_length_bytes {
        issues.push(ContentIssue::TotalBytesExceeded);
    }
    helpers::validate_partition(manifest, state, &mut issues);
    if matches!(state.terminal, ContentTerminal::Verified | ContentTerminal::Durable)
        && (!state.missing_chunk_refs.is_empty() || state.verified_bytes != manifest.total_length_bytes)
    {
        issues.push(ContentIssue::PartialStateMismatch);
    }
    match (state.event_count, state.last_sequence) {
        (0, None) => {}
        (count, Some(sequence)) if u64::try_from(count).ok() == sequence.checked_add(1) => {}
        _ => issues.push(ContentIssue::PartialStateMismatch),
    }
    if state.failure.is_some()
        && !matches!(state.terminal, ContentTerminal::Retryable | ContentTerminal::Failed | ContentTerminal::Uncertain)
    {
        issues.push(ContentIssue::PartialStateMismatch);
    }
    debug_assert!(!issues.is_empty() || state.schema == CONTENT_PARTIAL_STATE_SCHEMA);
    debug_assert!(!issues.is_empty() || state.generation > 0);
    issues
}

pub fn validate_content_event(profile: &ContentAdapterProfile, event: &ContentEvent) -> Vec<ContentIssue> {
    let mut issues = Vec::new();
    if event.schema != CONTENT_EVENT_SCHEMA {
        issues.push(ContentIssue::SchemaMismatch("content-event"));
    }
    validate_ref(crate::shared::FieldTag("content-event-operation-ref"), &event.operation_ref, &mut issues);
    validate_ref(crate::shared::FieldTag("content-event-manifest-ref"), &event.manifest_ref, &mut issues);
    if let Some(chunk_ref) = event.chunk_ref.as_deref() {
        validate_ref(crate::shared::FieldTag("content-event-chunk-ref"), chunk_ref, &mut issues);
    }
    if event.observed_bytes > profile.bounds.max_total_bytes {
        issues.push(ContentIssue::TotalBytesExceeded);
    }
    if usize::try_from(event.sequence).map_or(true, |sequence| sequence >= profile.bounds.max_events) {
        issues.push(ContentIssue::EventLimitExceeded);
    }
    if matches!(event.terminal, ContentTerminal::Verified | ContentTerminal::Durable) && event.failure.is_some() {
        issues.push(ContentIssue::PartialStateMismatch);
    }
    if event.failure.is_some()
        && !matches!(event.terminal, ContentTerminal::Retryable | ContentTerminal::Failed | ContentTerminal::Uncertain)
    {
        issues.push(ContentIssue::PartialStateMismatch);
    }
    validate_ref_list("content-event-evidence-ref", &event.evidence_refs, &mut issues);
    issues.reserve(REQUIRED_CONTENT_NON_CLAIMS.len());
    for required in REQUIRED_CONTENT_NON_CLAIMS {
        if !event.non_claims.contains(&required) {
            issues.push(ContentIssue::MissingNonClaim(required.as_str()));
        }
    }
    debug_assert!(!issues.is_empty() || event.schema == CONTENT_EVENT_SCHEMA);
    debug_assert!(!issues.is_empty() || event.observed_bytes <= profile.bounds.max_total_bytes);
    issues
}

pub fn validate_adapter_status(profile: &ContentAdapterProfile, status: &ContentAdapterStatus) -> Vec<ContentIssue> {
    let mut issues = validate_content_profile(profile);
    if status.schema != CONTENT_STATUS_SCHEMA {
        issues.push(ContentIssue::SchemaMismatch("content-adapter-status"));
    }
    if status.profile_ref != profile.profile_ref {
        issues.push(ContentIssue::ProfileMismatch);
    }
    if status.class != profile.class {
        issues.push(ContentIssue::AdapterMismatch);
    }
    if status.generation == 0 {
        issues.push(ContentIssue::ZeroBound("content-status-generation"));
    }
    if status.active_operations > profile.bounds.max_concurrent_operations {
        issues.push(ContentIssue::ConcurrencyExceeded);
    }
    if status.queued_bytes > profile.bounds.max_queued_bytes {
        issues.push(ContentIssue::QueueExceeded);
    }
    if status.terminal_counts.len() > profile.bounds.max_status_entries
        || status.issues.len() > profile.bounds.max_status_entries
    {
        issues.push(ContentIssue::EventLimitExceeded);
    }
    if status.terminal_counts.windows(CONTENT_ADJACENT_PAIR_WIDTH).any(|pair| pair[0].0 >= pair[1].0) {
        issues.push(ContentIssue::DuplicateValue("content-status-terminal-count"));
    }
    if let Some(hint_ref) = status.backend_hint_ref.as_deref() {
        validate_ref(crate::shared::FieldTag("content-backend-hint-ref"), hint_ref, &mut issues);
    }
    for required in REQUIRED_CONTENT_NON_CLAIMS {
        if !status.non_claims.contains(&required) {
            issues.push(ContentIssue::MissingNonClaim(required.as_str()));
        }
    }
    debug_assert!(!issues.is_empty() || status.schema == CONTENT_STATUS_SCHEMA);
    debug_assert!(!issues.is_empty() || status.generation > 0);
    issues
}
