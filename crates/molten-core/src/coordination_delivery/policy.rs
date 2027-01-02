#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod request;
mod state;

use super::*;

const MAX_VALIDATION_ISSUES: usize = 64;

pub fn validate_dispatch_rule(policy: &DispatchRule) -> Result<(), Vec<DispatchError>> {
    let mut issues = Vec::with_capacity(MAX_VALIDATION_ISSUES);
    if policy.schema != DELIVERY_POLICY_SCHEMA || !valid_dispatch_id(&policy.policy_id) {
        issues.push(DispatchError::InvalidPolicy);
    }
    let has_valid_timeouts = policy.visibility_lease_ticks > 0
        && policy.visibility_lease_ticks <= MAX_DELIVERY_TICKS
        && policy.dead_letter_retention_ticks > 0
        && policy.dead_letter_retention_ticks <= MAX_DELIVERY_TICKS;
    let has_valid_retries = policy.maximum_attempts > 0
        && policy.maximum_attempts <= MAX_DELIVERY_ATTEMPTS
        && policy.retry_base_backoff_ticks > 0
        && policy.retry_base_backoff_ticks <= policy.retry_maximum_backoff_ticks
        && policy.retry_maximum_backoff_ticks <= MAX_DELIVERY_TICKS;
    if !has_valid_timeouts || !has_valid_retries {
        issues.push(DispatchError::InvalidPolicy);
    }
    for capacity in [
        policy.ready_max_items,
        policy.in_flight_max_items,
        policy.retry_max_items,
        policy.dead_letter_max_items,
    ] {
        if capacity == 0 || capacity > MAX_DELIVERY_COLLECTION_ITEMS {
            issues.push(DispatchError::InvalidPolicy);
        }
    }
    let has_valid_metadata =
        policy.metadata_limit_bytes > 0 && policy.metadata_limit_bytes <= MAX_DELIVERY_METADATA_BYTES;
    let has_valid_status = policy.status_max_items > 0 && policy.status_max_items <= MAX_DELIVERY_STATUS_ITEMS;
    if !has_valid_metadata || !has_valid_status {
        issues.push(DispatchError::InvalidPolicy);
    }
    let authority_refs = [
        &policy.completion_authority_ref,
        &policy.expiry_authority_ref,
        &policy.redrive_authority_ref,
        &policy.retention_authority_ref,
    ];
    if !valid_dispatch_id(&policy.dead_letter_queue_id)
        || authority_refs.into_iter().any(|reference| !valid_dispatch_ref(reference))
    {
        issues.push(DispatchError::InvalidReference);
    }
    let has_valid_classes = !policy.retryable_failure_classes.is_empty()
        && policy.retryable_failure_classes.iter().all(|value| valid_failure_class(value))
        && policy.poison_failure_classes.iter().all(|value| valid_failure_class(value));
    if !has_valid_classes || !policy.retryable_failure_classes.is_disjoint(&policy.poison_failure_classes) {
        issues.push(DispatchError::InvalidPolicy);
    }
    if policy.non_claims != required_dispatch_non_claims() {
        issues.push(DispatchError::InvalidPolicy);
    }
    debug_assert!(issues.len() <= MAX_VALIDATION_ISSUES);
    debug_assert!(!issues.is_empty() || policy.visibility_lease_ticks > 0);
    finish_validation(issues)
}

pub fn validate_dispatch_manifest(
    manifest: &DispatchManifest,
    policy: &DispatchRule,
) -> Result<(), Vec<DispatchError>> {
    let mut issues = Vec::with_capacity(MAX_VALIDATION_ISSUES);
    let has_valid_identity = manifest.schema == DELIVERY_MANIFEST_SCHEMA
        && valid_dispatch_id(&manifest.extension_id)
        && valid_dispatch_id(&manifest.service_id)
        && manifest.service_generation > 0;
    let has_valid_refs =
        valid_dispatch_ref(&manifest.implementation_ref) && valid_dispatch_ref(&manifest.time_profile_ref);
    if !has_valid_identity || !has_valid_refs {
        issues.push(DispatchError::InvalidManifest);
    }
    if manifest.policy_ref != identify_dispatch_policy(policy) {
        issues.push(DispatchError::PolicyMismatch);
    }
    let actual_ports = manifest.port_bindings.keys().map(String::as_str).collect::<alloc::collections::BTreeSet<_>>();
    let required_ports = REQUIRED_DELIVERY_PORTS.into_iter().collect::<alloc::collections::BTreeSet<_>>();
    if actual_ports != required_ports || manifest.port_bindings.values().any(|reference| !valid_dispatch_ref(reference))
    {
        issues.push(DispatchError::InvalidManifest);
    }
    if manifest.non_claims != required_dispatch_non_claims() {
        issues.push(DispatchError::InvalidManifest);
    }
    if validate_dispatch_rule(policy).is_err() {
        issues.push(DispatchError::InvalidPolicy);
    }
    debug_assert!(issues.len() <= MAX_VALIDATION_ISSUES);
    debug_assert!(!issues.is_empty() || manifest.service_generation > 0);
    finish_validation(issues)
}

pub fn validate_dispatch_state(
    state: &DispatchLedger,
    manifest: &DispatchManifest,
    policy: &DispatchRule,
) -> Result<(), Vec<DispatchError>> {
    let mut issues = Vec::with_capacity(MAX_VALIDATION_ISSUES);
    let has_valid_header = state.schema == DELIVERY_STATE_SCHEMA
        && valid_dispatch_id(&state.queue_id)
        && state.service_generation == manifest.service_generation;
    let has_valid_cursors = state.consistency_epoch > 0 && state.next_sequence > 0 && state.next_fencing_token > 0;
    if !has_valid_header || !has_valid_cursors {
        issues.push(DispatchError::InvalidState);
    }
    if state.policy_ref != manifest.policy_ref || state.policy_ref != identify_dispatch_policy(policy) {
        issues.push(DispatchError::PolicyMismatch);
    }
    state::validate_ledger_collections(state, policy, &mut issues);
    finish_validation(issues)
}

pub fn validate_dispatch_request(
    request: &DispatchCall,
    state: &DispatchLedger,
    manifest: &DispatchManifest,
    policy: &DispatchRule,
) -> Result<(), Vec<DispatchError>> {
    let mut issues = Vec::with_capacity(MAX_VALIDATION_ISSUES);
    if request.schema != DELIVERY_REQUEST_SCHEMA {
        issues.push(DispatchError::SchemaMismatch);
    }
    if request.queue_id != state.queue_id {
        issues.push(DispatchError::QueueMismatch);
    }
    if request.service_generation != state.service_generation
        || request.service_generation != manifest.service_generation
    {
        issues.push(DispatchError::GenerationMismatch);
    }
    if request.consistency_epoch != state.consistency_epoch {
        issues.push(DispatchError::ConsistencyEpochMismatch);
    }
    if !request.currentness.is_current() {
        issues.push(DispatchError::CurrentnessRequired);
    }
    if request.engine_epoch == 0 {
        issues.push(DispatchError::EngineEpochRequired);
    }
    if request.time_profile_ref != manifest.time_profile_ref {
        issues.push(DispatchError::LogicalTimeProfileMismatch);
    }
    if request.logical_tick > MAX_DELIVERY_TICKS {
        issues.push(DispatchError::LogicalTimeRequired);
    }
    if !valid_dispatch_ref(&request.operation_id) || !valid_dispatch_id(&request.actor_id) {
        issues.push(DispatchError::InvalidIdentifier);
    }
    request::validate_required_refs(request, manifest, policy, &mut issues);
    request::validate_operation(&request.operation, state, policy, &mut issues);
    debug_assert!(issues.len() <= MAX_VALIDATION_ISSUES);
    debug_assert!(!issues.is_empty() || request.queue_id == state.queue_id);
    finish_validation(issues)
}

#[must_use]
pub fn required_dispatch_non_claims() -> Vec<String> {
    REQUIRED_DELIVERY_NON_CLAIMS.iter().map(|value| (*value).to_string()).collect()
}

pub(crate) fn valid_dispatch_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_DELIVERY_ID_BYTES
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
}

pub(crate) fn valid_dispatch_ref(value: &str) -> bool {
    value.len() <= MAX_DELIVERY_REF_BYTES && crate::shared::is_canonical_blake3_ref(value)
}

pub(crate) fn valid_failure_class(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_DELIVERY_CLASS_BYTES
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_'))
}

fn exceeds_bound(count: usize, maximum: u32) -> bool {
    u32::try_from(count).map_or(true, |count| count > maximum)
}

fn finish_validation(mut issues: Vec<DispatchError>) -> Result<(), Vec<DispatchError>> {
    assert!(issues.len() <= MAX_VALIDATION_ISSUES);
    issues.sort_by_key(DispatchError::code);
    issues.dedup();
    if issues.is_empty() { Ok(()) } else { Err(issues) }
}
