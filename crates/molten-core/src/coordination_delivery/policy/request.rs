use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn validate_required_refs(
    request: &DispatchCall,
    manifest: &DispatchManifest,
    policy: &DispatchRule,
    issues: &mut Vec<DispatchError>,
) {
    if request.authority_refs.is_empty() || request.authority_refs.iter().any(|value| !valid_dispatch_ref(value)) {
        issues.push(DispatchError::MissingAuthority);
    }
    if !request.policy_refs.contains(&manifest.policy_ref)
        || request.policy_refs.iter().any(|value| !valid_dispatch_ref(value))
        || manifest.policy_ref != identify_dispatch_policy(policy)
    {
        issues.push(DispatchError::MissingPolicy);
    }
    if request.resource_refs.is_empty() || request.resource_refs.iter().any(|value| !valid_dispatch_ref(value)) {
        issues.push(DispatchError::MissingResource);
    }
    if request.evidence_refs.is_empty() || request.evidence_refs.iter().any(|value| !valid_dispatch_ref(value)) {
        issues.push(DispatchError::MissingEvidence);
    }
}

pub(super) fn validate_operation(
    operation: &DispatchOperation,
    state: &DispatchLedger,
    policy: &DispatchRule,
    issues: &mut Vec<DispatchError>,
) {
    let before = issues.len();
    match operation {
        DispatchOperation::Enqueue {
            item_ref,
            content_ref,
            metadata_ref,
            metadata_bytes,
        } => {
            if !valid_dispatch_ref(item_ref) || !valid_dispatch_ref(content_ref) || !valid_dispatch_ref(metadata_ref) {
                issues.push(DispatchError::InvalidReference);
            }
            if *metadata_bytes > policy.metadata_limit_bytes {
                issues.push(DispatchError::MetadataLimitExceeded);
            }
        }
        DispatchOperation::Claim => {}
        DispatchOperation::Acknowledge { token }
        | DispatchOperation::ExtendLease { token }
        | DispatchOperation::ExpireLease { token }
        | DispatchOperation::NegativeAcknowledge { token, .. } => {
            if token.queue_id != state.queue_id
                || token.policy_ref != state.policy_ref
                || token.token_ref != identify_dispatch_token(token)
            {
                issues.push(DispatchError::TokenMismatch);
            }
        }
        DispatchOperation::Redrive { item_ref } => {
            if !valid_dispatch_ref(item_ref) {
                issues.push(DispatchError::InvalidReference);
            }
        }
        DispatchOperation::CleanupDeadLetter { through_tick } => {
            if *through_tick > MAX_DELIVERY_TICKS {
                issues.push(DispatchError::LogicalTimeRequired);
            }
        }
    }
    if let DispatchOperation::NegativeAcknowledge { failure_class, .. } = operation
        && !valid_failure_class(failure_class)
    {
        issues.push(DispatchError::FailureClassUnsupported);
    }
    debug_assert!(issues.len() >= before);
    debug_assert!(issues.len() <= MAX_VALIDATION_ISSUES);
}
