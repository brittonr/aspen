//! Bounded restart and owned-state cleanup: the restart decision, the scheduled restart demand,
//! final statuses, retractions, the cleanup receipt and the retention input it feeds.

use alloc::collections::*;

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::codec::*;
use super::episode::*;
use super::types::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::roster::*;

/// The restart decision for the suite's attempt, budget, backoff slot and evidence.
// r[impl molten.sam_service_supervision_cleanup.spec.bounded_restart]
pub(super) fn evaluate_restart(suite: &ServiceSupervisionSuite) -> Result<RestartEvaluation> {
    let backoff_slot = suite
        .restart_attempt
        .checked_mul(suite.restart_policy.backoff_steps)
        .ok_or_else(|| denied("service restart backoff overflow"))?;
    let is_budget_exhausted = suite.restart_attempt >= suite.restart_policy.max_attempts;
    let attempt = if is_budget_exhausted {
        suite.restart_attempt
    } else {
        suite.restart_attempt.checked_add(1).ok_or_else(|| denied("service restart attempt overflow"))?
    };
    let (decision, diagnostic) = restart_outcome(suite, is_budget_exhausted, backoff_slot);
    Ok(RestartEvaluation {
        decision: decision.to_string(),
        attempt,
        backoff_slot,
        diagnostics: diagnostic.into_iter().map(str::to_string).collect(),
    })
}

/// The decision and its diagnostic, checked in the shell's order.
fn restart_outcome(
    suite: &ServiceSupervisionSuite,
    is_budget_exhausted: bool,
    backoff_slot: u64,
) -> (&'static str, Option<&'static str>) {
    if !suite.evidence.revocation_refs.is_empty() {
        return ("deny", Some("service owner authority revoked"));
    }
    if suite.evidence.authority_refs.is_empty() {
        return ("deny", Some("missing restart authority evidence"));
    }
    if suite.evidence.resource_refs.is_empty() {
        return ("deny", Some("missing restart resource evidence"));
    }
    if is_budget_exhausted {
        return ("deny", Some("restart attempt budget exhausted"));
    }
    if suite.logical_step < backoff_slot {
        return ("backoff", Some("logical backoff slot has not elapsed"));
    }
    ("pass", None)
}

pub(super) fn restart_decision_value(
    suite: &ServiceSupervisionSuite,
    restart: &RestartEvaluation,
    failure_lifecycle_ref: &str,
) -> Result<PackedValue> {
    let mut prior_lifecycle_refs = suite.evidence.prior_lifecycle_refs.clone();
    prior_lifecycle_refs.push(failure_lifecycle_ref.to_string());
    service_restart_decision_value(&ServiceRestartDecisionInput {
        decision: restart.decision.clone(),
        service_id: suite.manifest.service_id.clone(),
        manifest_ref: Some(suite.manifest.manifest_ref.clone()),
        policy_ref: suite.restart_policy.policy_ref.clone(),
        attempt: restart.attempt,
        max_attempts: suite.restart_policy.max_attempts,
        window_step: suite.logical_step,
        backoff_slot: restart.backoff_slot,
        prior_lifecycle_refs,
        authority_refs: suite.evidence.authority_refs.clone(),
        resource_refs: suite.evidence.resource_refs.clone(),
        diagnostics: restart.diagnostics.clone(),
    })
}

/// The restart demand a passing decision schedules.
pub(super) fn scheduled_demands(
    suite: &ServiceSupervisionSuite,
    restart: &RestartEvaluation,
) -> Result<Vec<PackedValue>> {
    if restart.decision != "pass" {
        return Ok(Vec::new());
    }
    let requester_ref = suite
        .evidence
        .authority_refs
        .first()
        .cloned()
        .ok_or_else(|| denied("restart pass requires authority ref"))?;
    let demand = service_demand_value(&ServiceDemandInput {
        demand_id: format!("restart:{}:{}", suite.manifest.service_id, restart.attempt),
        service_id: suite.manifest.service_id.clone(),
        requester_ref,
        manifest_ref: Some(suite.manifest.manifest_ref.clone()),
        policy_refs: suite.manifest.policy_refs.clone(),
    })?;
    Ok(vec![demand])
}

/// The final status a denied restart publishes: `stopped` under revocation, `failed` otherwise.
pub(super) fn final_status_values(
    suite: &ServiceSupervisionSuite,
    failure_ref: &str,
    restart: &RestartEvaluation,
    restart_decision_ref: &str,
    monitor_refs: &[String],
) -> Result<Vec<PackedValue>> {
    if restart.decision != "deny" {
        return Ok(Vec::new());
    }
    let state = if suite.evidence.revocation_refs.is_empty() {
        "failed"
    } else {
        "stopped"
    };
    let failure_refs = vec![failure_ref.to_string(), restart_decision_ref.to_string()];
    let status = supervision_status_value(suite, state, failure_refs, restart.attempt, monitor_refs)?;
    Ok(vec![status])
}

/// Cleans the service's owned state when the restart is denied or its authority is revoked.
// r[impl molten.sam_service_supervision.spec.cleanup]
// r[impl molten.sam_service_supervision_cleanup.spec.owned_cleanup]
pub(super) fn evaluate_cleanup(
    suite: &ServiceSupervisionSuite,
    restart: &RestartEvaluation,
    restart_decision_ref: &str,
) -> Result<CleanupEvaluation> {
    let is_cleanup_required = restart.decision == "deny" || !suite.evidence.revocation_refs.is_empty();
    if !is_cleanup_required {
        return Ok(CleanupEvaluation {
            cleanup_receipt: None,
            retractions: Vec::new(),
            retention_input: None,
        });
    }
    if !suite.owned_state.foreign_ref_claims.is_empty() {
        let diagnostics = vec!["foreign service-owned state cannot be proven".to_string()];
        let receipt = cleanup_receipt_value(suite, "deny", Vec::new(), diagnostics)?;
        return cleanup_evaluation(suite, receipt, Vec::new(), restart_decision_ref);
    }
    owned_state_cleanup_evaluation(suite, restart_decision_ref)
}

fn owned_state_cleanup_evaluation(
    suite: &ServiceSupervisionSuite,
    restart_decision_ref: &str,
) -> Result<CleanupEvaluation> {
    let targets = cleanup_targets(&suite.owned_state)?;
    let mut retractions = Vec::with_capacity(targets.len());
    let mut retraction_refs = Vec::with_capacity(targets.len());
    for target in targets {
        let retraction = retraction_value(suite, &target);
        retraction_refs.push(canonical_hash(&retraction));
        retractions.push(retraction);
    }
    let receipt = cleanup_receipt_value(suite, "pass", retraction_refs, Vec::new())?;
    cleanup_evaluation(suite, receipt, retractions, restart_decision_ref)
}

fn cleanup_evaluation(
    suite: &ServiceSupervisionSuite,
    cleanup_receipt: PackedValue,
    retractions: Vec<PackedValue>,
    restart_decision_ref: &str,
) -> Result<CleanupEvaluation> {
    let retention_input = retention_input_value(suite, &canonical_hash(&cleanup_receipt), restart_decision_ref);
    Ok(CleanupEvaluation {
        cleanup_receipt: Some(cleanup_receipt),
        retractions,
        retention_input: Some(retention_input),
    })
}

fn cleanup_receipt_value(
    suite: &ServiceSupervisionSuite,
    decision: &str,
    retraction_refs: Vec<String>,
    diagnostics: Vec<String>,
) -> Result<PackedValue> {
    let owned_state = &suite.owned_state;
    service_cleanup_receipt_value(&ServiceCleanupReceiptInput {
        decision: decision.to_string(),
        service_id: suite.manifest.service_id.clone(),
        manifest_ref: Some(suite.manifest.manifest_ref.clone()),
        authority_refs: suite.evidence.authority_refs.clone(),
        owned_assertion_refs: owned_state.owned_assertion_refs.clone(),
        observer_refs: owned_state.observer_refs.clone(),
        live_ref_refs: owned_state.live_ref_refs.clone(),
        exposed_ref_refs: owned_state.exposed_ref_refs.clone(),
        pending_effect_refs: owned_state.pending_effect_refs.clone(),
        retraction_refs,
        revocation_refs: suite.evidence.revocation_refs.clone(),
        retention_refs: suite.evidence.retention_policy_refs.clone(),
        diagnostics,
    })
}

/// Every owned target, deduplicated and ordered by kind then ref.
fn cleanup_targets(owned_state: &ServiceOwnedState) -> Result<Vec<CleanupTarget>> {
    let groups: [(&str, &[String]); 5] = [
        ("owned-assertion", owned_state.owned_assertion_refs.as_slice()),
        ("observer", owned_state.observer_refs.as_slice()),
        ("live-ref", owned_state.live_ref_refs.as_slice()),
        ("exposed-ref", owned_state.exposed_ref_refs.as_slice()),
        ("pending-effect", owned_state.pending_effect_refs.as_slice()),
    ];
    let total = groups
        .iter()
        .try_fold(0_usize, |total, (_, refs)| total.checked_add(refs.len()))
        .ok_or_else(|| denied("service cleanup target count overflow"))?;
    ensure_count_at_most(total, "service cleanup targets")?;
    let targets: BTreeSet<CleanupTarget> = groups
        .into_iter()
        .flat_map(|(kind, refs)| {
            refs.iter().map(move |target_ref| CleanupTarget {
                kind: kind.to_string(),
                target_ref: target_ref.clone(),
            })
        })
        .collect();
    Ok(targets.into_iter().collect())
}

fn retraction_value(suite: &ServiceSupervisionSuite, target: &CleanupTarget) -> PackedValue {
    record("service-retraction-v1", vec![
        string(SERVICE_RETRACTION_SCHEMA),
        string_field("service-id", &suite.manifest.service_id),
        string_field("manifest", &suite.manifest.manifest_ref),
        string_field("kind", &target.kind),
        string_field("target", &target.target_ref),
        refs_field("authority", &suite.evidence.authority_refs),
        refs_field("revocations", &suite.evidence.revocation_refs),
        passing_checks(&["service-owned-retraction", "no-foreign-delete", "retention-still-gates"]),
    ])
}

// r[impl molten.sam_service_supervision_cleanup.spec.cleanup_replay_retention]
fn retention_input_value(
    suite: &ServiceSupervisionSuite,
    cleanup_receipt_ref: &str,
    restart_decision_ref: &str,
) -> PackedValue {
    record("service-retention-input-v1", vec![
        string(SERVICE_RETENTION_INPUT_SCHEMA),
        string_field("service-id", &suite.manifest.service_id),
        string_field("cleanup", cleanup_receipt_ref),
        string_field("restart-decision", restart_decision_ref),
        refs_field("retention-policy", &suite.evidence.retention_policy_refs),
        passing_checks(&[
            "cleanup-is-input-evidence",
            "retention-policy-still-decides",
            "no-physical-delete",
        ]),
    ])
}
