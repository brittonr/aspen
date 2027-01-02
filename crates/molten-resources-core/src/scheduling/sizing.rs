//! Placement fit against admitted capacity evidence, and taint/toleration matching.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Evaluate whether a placement request fits within capacity.
pub fn evaluate_placement_fit(request: &PlacementRequest) -> Result<PlacementDecision> {
    validate_placement_request(request)?;
    let Some(capacity) = request.target_capacity_evidence.as_ref() else {
        return Ok(PlacementDecision {
            decision: "defer".to_string(),
            target_ref: None,
            quota_consumed: None,
            diagnostics: vec!["missing capacity evidence".to_string()],
        });
    };
    require_refs(&capacity.evidence_refs, "capacity evidence ref")?;
    let Some(remaining) = remaining_capacity(capacity, &request.requests) else {
        return Ok(PlacementDecision {
            decision: "deny".to_string(),
            target_ref: Some(capacity.target_ref.clone()),
            quota_consumed: None,
            diagnostics: vec!["resource request exceeds available capacity".to_string()],
        });
    };
    debug_assert!(remaining.cpu_millis <= capacity.available_cpu_millis);
    debug_assert!(remaining.memory_bytes <= capacity.available_memory_bytes);
    Ok(PlacementDecision {
        decision: "pass".to_string(),
        target_ref: Some(capacity.target_ref.clone()),
        quota_consumed: Some(remaining),
        diagnostics: Vec::new(),
    })
}

fn validate_placement_request(request: &PlacementRequest) -> Result<()> {
    require_ref(&request.workload_ref, FieldLabel("workload ref"))?;
    validate_non_empty(&request.workload_type, FieldLabel("workload type"))?;
    require_ref(&request.quota_ref, FieldLabel("quota ref"))?;
    require_ref(&request.assignment_authority_ref, FieldLabel("assignment authority ref"))?;
    if request.requests.cpu_millis > request.limits.cpu_millis {
        return Err(ResourceError::Denied(Denial::RequestExceedsLimit { resource: "cpu" }));
    }
    if request.requests.memory_bytes > request.limits.memory_bytes {
        return Err(ResourceError::Denied(Denial::RequestExceedsLimit { resource: "memory" }));
    }
    ensure_count_at_most("constraint", request.constraints.len(), CountLimit(MAX_CONSTRAINTS))?;
    request
        .constraints
        .iter()
        .try_for_each(|constraint| validate_non_empty(&constraint.key, FieldLabel("constraint key")))
}

/// Capacity left after admitting `requests`, or `None` when any dimension does not fit.
fn remaining_capacity(capacity: &CapacityEvidence, requests: &ResourceAmounts) -> Option<ResourceAmounts> {
    Some(ResourceAmounts {
        cpu_millis: capacity.available_cpu_millis.checked_sub(requests.cpu_millis)?,
        memory_bytes: capacity.available_memory_bytes.checked_sub(requests.memory_bytes)?,
        storage_bytes: capacity.available_storage_bytes.checked_sub(requests.storage_bytes)?,
        network_mbps: capacity.available_network_mbps.checked_sub(requests.network_mbps)?,
    })
}

/// Evaluate taint/toleration matching, returning the effects of every untolerated taint.
pub fn evaluate_taint_toleration_match(taints: &[Taint], tolerations: &[Toleration]) -> Result<Vec<TaintEffect>> {
    ensure_count_at_most("taint", taints.len(), CountLimit(MAX_TAINT_TOLERATION_PAIRS))?;
    ensure_count_at_most("toleration", tolerations.len(), CountLimit(MAX_TAINT_TOLERATION_PAIRS))?;
    Ok(taints
        .iter()
        .filter(|taint| !tolerations.iter().any(|toleration| tolerates(toleration, taint)))
        .map(|taint| taint.effect)
        .collect())
}

fn tolerates(toleration: &Toleration, taint: &Taint) -> bool {
    let is_key_match = match toleration.operator {
        TolerationOperator::Equal => toleration.key == taint.key,
        TolerationOperator::Exists => true,
    };
    let is_value_match = match (&toleration.operator, &toleration.value) {
        (TolerationOperator::Equal, Some(value)) => value == &taint.value,
        (TolerationOperator::Exists, _) => true,
        _ => false,
    };
    let is_effect_match = toleration.effect.is_none_or(|effect| effect == taint.effect);
    is_key_match && is_value_match && is_effect_match
}
