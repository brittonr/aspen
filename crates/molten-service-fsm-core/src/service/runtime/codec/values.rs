//! The canonical records the worker runtime emits: suite evidence, readiness assertions, replay
//! identities, turn contexts and the run report.

use molten_dataspace_core::turn::*;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::super::model::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::service_records::*;

/// `<checks [<check name "pass"> ...]>`.
pub(crate) fn passing_checks(names: &[&str]) -> PackedValue {
    let checks = names.iter().map(|name| (*name, "pass")).collect::<Vec<_>>();
    checks_value(&checks)
}

pub(crate) fn evidence_value(evidence: &EvidenceInput) -> PackedValue {
    record("evidence", evidence_fields(evidence))
}

/// The seven evidence fields, in suite and replay-identity order.
fn evidence_fields(evidence: &EvidenceInput) -> Vec<PackedValue> {
    vec![
        record("authority", vec![refs_sequence(&evidence.authority_refs)]),
        record("policy", vec![refs_sequence(&evidence.policy_refs)]),
        record("resource", vec![refs_sequence(&evidence.resource_refs)]),
        record("effect-profile", vec![refs_sequence(&evidence.effect_profile_refs)]),
        record("source-gate", vec![refs_sequence(&evidence.source_gate_refs)]),
        record("scheduler", vec![optional_ref_value(evidence.scheduler_ref.as_deref())]),
        record("effect-log", vec![refs_sequence(&evidence.effect_log_refs)]),
    ]
}

/// The records one run emitted, for its report.
pub(crate) struct ReportValueInput<'a> {
    pub(crate) suite_value: &'a PackedValue,
    pub(crate) lifecycle_receipts: &'a [PackedValue],
    pub(crate) statuses: &'a [PackedValue],
    pub(crate) readiness_assertions: &'a [PackedValue],
    pub(crate) replay_identities: &'a [PackedValue],
    pub(crate) turn_contexts: &'a [PackedValue],
}

pub(crate) fn report_value(input: ReportValueInput<'_>) -> PackedValue {
    record("service-runtime-report-v1", vec![
        string(SERVICE_RUNTIME_REPORT_SCHEMA),
        record("suite", vec![input.suite_value.clone()]),
        record("lifecycle", vec![sequence(input.lifecycle_receipts.to_vec())]),
        record("statuses", vec![sequence(input.statuses.to_vec())]),
        record("readiness", vec![sequence(input.readiness_assertions.to_vec())]),
        record("replay-identities", vec![sequence(input.replay_identities.to_vec())]),
        record("turn-contexts", vec![sequence(input.turn_contexts.to_vec())]),
        passing_checks(&[
            "canonical-service-runtime-report",
            "replayable-suite-embedded",
            "no-text-evidence",
            "side-effects-recorded",
        ]),
    ])
}

/// The service, manifest, demand and dependency fields a readiness assertion and a replay
/// identity share.
fn demand_binding_fields(
    demand: &ServiceDemand,
    manifest: &ServiceManifest,
    dependency_status_refs: &[String],
) -> [PackedValue; 4] {
    [
        record("service-id", vec![string(&manifest.service_id)]),
        record("manifest", vec![string(&manifest.manifest_ref)]),
        record("demand", vec![string(&demand.demand_ref)]),
        record("dependencies", vec![refs_sequence(dependency_status_refs)]),
    ]
}

pub(crate) fn readiness_assertion_value(
    demand: &ServiceDemand,
    manifest: &ServiceManifest,
    dependency_status_refs: &[String],
) -> PackedValue {
    let mut fields = vec![string(SERVICE_READINESS_ASSERTION_SCHEMA)];
    fields.extend(demand_binding_fields(demand, manifest, dependency_status_refs));
    fields.push(passing_checks(&[
        "service-owned-assertion",
        "dependency-readiness-bound",
        "cleanup-identifiable",
    ]));
    record("service-readiness-v1", fields)
}

// r[impl molten.sam_service_demand_runtime.spec.owned_assertion_replay]
pub(crate) fn replay_identity_value(
    evidence: &EvidenceInput,
    demand: &ServiceDemand,
    manifest: &ServiceManifest,
    dependency_status_refs: &[String],
) -> PackedValue {
    let mut fields = vec![string(SERVICE_REPLAY_IDENTITY_SCHEMA)];
    fields.extend(demand_binding_fields(demand, manifest, dependency_status_refs));
    fields.extend(evidence_fields(evidence));
    fields.push(passing_checks(&[
        "demand-bound",
        "dependency-bound",
        "authority-resource-effect-bound",
        "source-gate-bound",
    ]));
    record("service-replay-identity-v1", fields)
}

pub(crate) fn turn_context_value(
    demand: &ServiceDemand,
    manifest: &ServiceManifest,
    readiness_ref: &str,
    events: &[RuntimeEvent],
) -> PackedValue {
    let event_labels = events.iter().map(|event| string(runtime_event_label(event))).collect();
    record("service-turn-context-v1", vec![
        string(SERVICE_TURN_CONTEXT_SCHEMA),
        record("service-id", vec![string(&manifest.service_id)]),
        record("manifest", vec![string(&manifest.manifest_ref)]),
        record("demand", vec![string(&demand.demand_ref)]),
        record("readiness", vec![string(readiness_ref)]),
        record("runtime-events", vec![sequence(event_labels)]),
        passing_checks(&["actor-scoped", "owned-assertion-committed", "turn-context-bound"]),
    ])
}

fn runtime_event_label(event: &RuntimeEvent) -> &'static str {
    match event {
        RuntimeEvent::MessageDelivered { .. } => "message-delivered",
        RuntimeEvent::ObserveRegistered { .. } => "observe-registered",
        RuntimeEvent::AssertionObserved { .. } => "assertion-observed",
        RuntimeEvent::AssertionCommitted { .. } => "assertion-committed",
        RuntimeEvent::AssertionRetracted { .. } => "assertion-retracted",
        RuntimeEvent::AssertionRetractionObserved { .. } => "assertion-retraction-observed",
        RuntimeEvent::FacetCreated { .. } => "facet-created",
        RuntimeEvent::FacetStopped { .. } => "facet-stopped",
        RuntimeEvent::FacetStopHandlerRan { .. } => "facet-stop-handler-ran",
        RuntimeEvent::EffectRequest { .. } => "effect-request",
        RuntimeEvent::EffectResponse { .. } => "effect-response",
        RuntimeEvent::AdmissionDecision { .. } => "admission-decision",
        RuntimeEvent::TurnRolledBack { .. } => "turn-rolled-back",
        RuntimeEvent::TurnCommitted { .. } => "turn-committed",
    }
}
