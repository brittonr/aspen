#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const PROMOTION_REQUEST_CONTEXT: &str = "onixresearch.molten.world-promotion.request.v1";
const PROMOTION_ATTEMPT_CONTEXT: &str = "onixresearch.molten.world-promotion.attempt.v1";

/// The four promotion identity roles, evaluated together at the origin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolloutDigest {
    pub operation_ref: super::WorldPromotionOperationRef,
    pub canonical_request_ref: super::WorldPromotionRequestRef,
    pub attempt_ref: super::WorldReleaseAttemptRef,
    pub generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RolloutRetryDecision {
    New,
    Replay,
    IncompatibleRequest,
}

/// Replay is bound to the logical operation and its canonical request. Two
/// distinct logical operations never merge, even when their request identities
/// or payload hashes are equal.
// r[impl molten.promotion_identity.request_binding]
// r[impl molten.promotion_identity.no_payload_merge]
pub fn evaluate_rollout_retry(candidate: &RolloutDigest, existing: Option<&RolloutDigest>) -> RolloutRetryDecision {
    match existing {
        None => RolloutRetryDecision::New,
        Some(existing) if existing.operation_ref != candidate.operation_ref => RolloutRetryDecision::New,
        Some(existing) if existing.canonical_request_ref == candidate.canonical_request_ref => {
            RolloutRetryDecision::Replay
        }
        Some(_) => RolloutRetryDecision::IncompatibleRequest,
    }
}

// r[impl molten.promotion_identity.roles]
pub fn rollout_digest(
    request: &super::RolloutRequest,
    intents: &[super::RolloutEffectIntent],
    generation: u64,
) -> Result<RolloutDigest, Vec<super::RolloutIssue>> {
    let canonical_request_ref = canonical_request_digest(request, intents)?;
    let attempt_ref = derived_reference(PROMOTION_ATTEMPT_CONTEXT, &[
        request.operation_ref.as_str(),
        canonical_request_ref.as_str(),
    ])?;
    Ok(RolloutDigest {
        operation_ref: request.operation_ref.clone(),
        canonical_request_ref,
        attempt_ref: super::WorldReleaseAttemptRef::new(attempt_ref)
            .map_err(|error| vec![super::RolloutIssue::TransactionalMapping(format!("{error:?}"))])?,
        generation,
    })
}

fn canonical_request_digest(
    request: &super::RolloutRequest,
    intents: &[super::RolloutEffectIntent],
) -> Result<super::WorldPromotionRequestRef, Vec<super::RolloutIssue>> {
    let mut hasher = blake3::Hasher::new_derive_key(PROMOTION_REQUEST_CONTEXT);
    update(&mut hasher, request.branch_id.as_str())?;
    update(&mut hasher, request.branch_class.as_str())?;
    update(&mut hasher, request.expected_head.as_str())?;
    update(&mut hasher, request.candidate_head.as_str())?;
    hasher.update(&request.expected_generation.to_be_bytes());
    update(&mut hasher, request.policy_ref.as_str())?;
    update(&mut hasher, request.authority.authority_ref.as_str())?;
    hasher.update(&request.authority.observed_generation.to_be_bytes());
    hasher.update(&[u8::from(request.authority.admitted)]);
    hasher.update(&[
        u8::from(request.intent_closure_complete),
        u8::from(request.simulation_only),
    ]);
    for intent in intents {
        hash_intent(&mut hasher, intent)?;
    }
    let digest = super::WorldPromotionRequestRef::new(format!("blake3:{}", hasher.finalize().to_hex()))
        .map_err(|error| vec![super::RolloutIssue::TransactionalMapping(format!("{error:?}"))])?;
    debug_assert!(digest.as_str().starts_with("blake3:"));
    debug_assert_eq!(digest.as_str().len(), 71);
    Ok(digest)
}

fn hash_intent(
    hasher: &mut blake3::Hasher,
    intent: &super::RolloutEffectIntent,
) -> Result<(), Vec<super::RolloutIssue>> {
    update(hasher, intent.intent_ref.as_str())?;
    update(hasher, intent.semantic_ref.as_str())?;
    update(hasher, intent.handler_ref.as_str())?;
    update(hasher, intent.adapter_ref.as_str())?;
    let release_class = intent.release_class.ok_or_else(|| {
        vec![super::RolloutIssue::IntentUnclassified(
            intent.intent_ref.as_str().to_string(),
        )]
    })?;
    update(hasher, release_class.as_str())
}

fn derived_reference(context: &str, fields: &[&str]) -> Result<String, Vec<super::RolloutIssue>> {
    let mut hasher = blake3::Hasher::new_derive_key(context);
    for field in fields {
        update(&mut hasher, field)?;
    }
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

fn update(hasher: &mut blake3::Hasher, value: &str) -> Result<(), Vec<super::RolloutIssue>> {
    let len_bytes = u64::try_from(value.len())
        .map_err(|_| vec![super::RolloutIssue::TransactionalMapping("frame-length".to_string())])?;
    hasher.update(&len_bytes.to_be_bytes());
    hasher.update(value.as_bytes());
    Ok(())
}
