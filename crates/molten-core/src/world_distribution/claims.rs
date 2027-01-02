use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.world_distribution.head_claims]
pub fn admit_remote_head_assertions(
    request: &ReplicaClaimAdmissionRequest,
) -> Result<ReplicaClaimAdmission, Vec<ReplicaMeshIssue>> {
    if request.max_claims == 0 || request.max_claims > MAX_WORLD_DISTRIBUTION_CLAIMS {
        return Err(vec![ReplicaMeshIssue::InvalidBounds("max-claims")]);
    }
    if request.claims.len() > request.max_claims {
        return Err(vec![ReplicaMeshIssue::ClaimLimitExceeded]);
    }
    let mut claims = request.claims.clone();
    claims.sort_by(|left, right| left.claim_ref.cmp(&right.claim_ref));
    let mut seen = alloc::collections::BTreeSet::new();
    for claim in &claims {
        validate_claim_envelope(claim)?;
        if !seen.insert(claim.claim_ref.clone()) {
            return Err(vec![ReplicaMeshIssue::ClaimEnvelopeInvalid(format!(
                "duplicate-claim:{}",
                claim.claim_ref
            ))]);
        }
    }

    let claim_count = claims.len();
    let mut admitted = Vec::with_capacity(claim_count);
    let mut denied = Vec::with_capacity(claim_count);
    for remote in claims {
        let decision = crate::world_head::plan_tip_transition(&crate::world_head::TipPlanRequest {
            claim_ref: remote.claim_ref.clone(),
            claim: remote.claim,
            current: request.current.clone(),
            history: request.history.clone(),
            policy: request.policy.clone(),
            authentication: remote.authentication,
            authority: remote.authority,
            currentness: remote.currentness,
            bounds: request.bounds.clone(),
        });
        match decision {
            crate::world_head::TipDecision::Admitted(plan) => admitted.push(plan),
            crate::world_head::TipDecision::Denied(mut issues) => {
                issues.sort();
                issues.dedup();
                denied.push(ReplicaClaimDenial {
                    claim_ref: remote.claim_ref,
                    issues,
                });
            }
            crate::world_head::TipDecision::Conflict(conflict) => {
                return Err(vec![ReplicaMeshIssue::ClaimConflictInvalid(conflict.conflict_ref)]);
            }
        }
    }
    admitted.sort_by(|left, right| left.claim_ref.cmp(&right.claim_ref));
    denied.sort_by(|left, right| left.claim_ref.cmp(&right.claim_ref));
    let conflict = crate::world_head::classify_tip_divergence(&admitted, request.bounds.max_conflicts)
        .map_err(|issues| vec![ReplicaMeshIssue::ClaimConflictInvalid(format!("{issues:?}"))])?;
    debug_assert_eq!(admitted.len().saturating_add(denied.len()), claim_count);
    debug_assert!(claim_count <= request.max_claims);
    Ok(ReplicaClaimAdmission {
        admitted,
        denied,
        conflict,
        selected_claim: None,
        head_mutation_authorized: false,
        non_claims: mesh_non_claims(),
    })
}

fn validate_claim_envelope(claim: &RemoteReplicaHeadClaim) -> Result<(), Vec<ReplicaMeshIssue>> {
    if claim.peer_ref.is_empty()
        || claim.peer_ref.len() > crate::dag_sync::MAX_DAG_DOMAIN_BYTES
        || claim.peer_ref.chars().any(char::is_control)
    {
        return Err(vec![ReplicaMeshIssue::ClaimEnvelopeInvalid(
            claim.claim_ref.as_str().to_string(),
        )]);
    }
    if claim.encoded_bytes == 0 || claim.encoded_bytes > MAX_WORLD_DISTRIBUTION_CLAIM_BYTES {
        return Err(vec![ReplicaMeshIssue::ClaimEnvelopeInvalid(format!(
            "claim-bytes:{}",
            claim.claim_ref
        ))]);
    }
    Ok(())
}
