//! The outcome of one demand: a started service, a denial, or a dependency wait.

use molten_preserves_core::build::*;

use super::super::codec::values::*;
use super::super::model::*;
use super::outputs::*;
use crate::error::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::service_records::*;

/// The demand a start acts on, with its resolved manifest and ready dependency statuses.
pub(crate) struct StartInput<'a> {
    pub(crate) evidence: &'a EvidenceInput,
    pub(crate) demand: &'a ServiceDemand,
    pub(crate) manifest: &'a ServiceManifest,
    pub(crate) dependency_status_refs: Vec<String>,
}

/// Starts the demanded service: commits its readiness assertion as the service actor and emits
/// its replay identity, turn context, ready status and passing start receipt.
pub(crate) fn start_outcome(
    runtime: &mut molten_dataspace_core::dataspace::RuntimeState,
    input: StartInput<'_>,
) -> Result<DemandOutcome> {
    let StartInput {
        evidence,
        demand,
        manifest,
        dependency_status_refs,
    } = input;
    let replay_identity = replay_identity_value(evidence, demand, manifest, &dependency_status_refs);
    let replay_identity_ref = canonical_hash(&replay_identity);
    let readiness = readiness_assertion_value(demand, manifest, &dependency_status_refs);
    let readiness_ref = canonical_hash(&readiness);
    let step = molten_dataspace_core::turn::RuntimeStep::Assert {
        actor: manifest.service_id.clone(),
        value: molten_dataspace_core::value::RuntimeValue::new(readiness.clone()),
    };
    let events = runtime.apply_step(&step);
    let turn_context = turn_context_value(demand, manifest, &readiness_ref, &events);
    let status = service_status_value(&ServiceStatusInput {
        service_id: manifest.service_id.clone(),
        state: "ready".to_string(),
        manifest_ref: Some(manifest.manifest_ref.clone()),
        demand_refs: vec![demand.demand_ref.clone()],
        dependency_status_refs,
        readiness_assertion_refs: vec![readiness_ref],
        failure_refs: Vec::new(),
        restart_count: 0,
        monitor_refs: Vec::new(),
        replay_refs: vec![replay_identity_ref],
    })?;
    let lifecycle_receipt = service_lifecycle_receipt_value(&ServiceLifecycleReceiptInput {
        operation: "start".to_string(),
        decision: "pass".to_string(),
        service_id: manifest.service_id.clone(),
        manifest_ref: Some(manifest.manifest_ref.clone()),
        status_ref: Some(canonical_hash(&status)),
        authority_refs: evidence.authority_refs.clone(),
        resource_refs: evidence.resource_refs.clone(),
        effect_profile_refs: evidence.effect_profile_refs.clone(),
        supervision_refs: Vec::new(),
        diagnostics: Vec::new(),
    })?;
    Ok(DemandOutcome {
        lifecycle_receipt,
        status: Some(status),
        readiness: Some(readiness),
        replay_identity: Some(replay_identity),
        turn_context: Some(turn_context),
    })
}

pub(crate) fn missing_manifest_outcome(demand: &ServiceDemand) -> Result<DemandOutcome> {
    deny_outcome(demand, None, "service demand has no matching manifest")
}

/// A start denied before any side effect.
pub(crate) fn deny_outcome(
    demand: &ServiceDemand,
    manifest: Option<&ServiceManifest>,
    diagnostic: &str,
) -> Result<DemandOutcome> {
    receipt_outcome(demand, manifest, ["start", "deny"], diagnostic)
}

/// A demand still waiting on a dependency that never became ready.
pub(crate) fn dependency_wait_outcome(
    demand: &ServiceDemand,
    manifest: Option<&ServiceManifest>,
    diagnostic: &str,
) -> Result<DemandOutcome> {
    receipt_outcome(demand, manifest, ["dependency-wait", "diagnostic"], diagnostic)
}

/// A demand whose dependencies can never be ready.
pub(crate) fn dependency_deny_outcome(
    demand: &ServiceDemand,
    manifest: Option<&ServiceManifest>,
    diagnostic: &str,
) -> Result<DemandOutcome> {
    receipt_outcome(demand, manifest, ["dependency-wait", "deny"], diagnostic)
}

/// An outcome of one `[operation, decision]` receipt carrying `diagnostic` and no evidence.
fn receipt_outcome(
    demand: &ServiceDemand,
    manifest: Option<&ServiceManifest>,
    [operation, decision]: [&str; 2],
    diagnostic: &str,
) -> Result<DemandOutcome> {
    let lifecycle_receipt = service_lifecycle_receipt_value(&ServiceLifecycleReceiptInput {
        operation: operation.to_string(),
        decision: decision.to_string(),
        service_id: demand.service_id.clone(),
        manifest_ref: manifest.map(|manifest| manifest.manifest_ref.clone()),
        status_ref: None,
        authority_refs: Vec::new(),
        resource_refs: Vec::new(),
        effect_profile_refs: Vec::new(),
        supervision_refs: Vec::new(),
        diagnostics: vec![diagnostic.to_string()],
    })?;
    Ok(DemandOutcome::receipt_only(lifecycle_receipt))
}
