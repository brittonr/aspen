//! Worker runtime tests: the suite scenarios, the replay property and byte parity with the shell.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod cases;
mod goldens;
mod parity;
mod property;

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::codec::values::*;
use super::*;
use crate::service_records::*;

fn test_ref(label: &str) -> String {
    canonical_hash(&record("service-runtime-test-ref", vec![string(label)]))
}

fn evidence() -> EvidenceInput {
    EvidenceInput {
        authority_refs: vec![test_ref("authority")],
        policy_refs: vec![test_ref("policy")],
        resource_refs: vec![test_ref("resource")],
        effect_profile_refs: vec![test_ref("effect")],
        source_gate_refs: vec![test_ref("source-gate")],
        scheduler_ref: Some(test_ref("scheduler")),
        effect_log_refs: vec![test_ref("effect-log")],
    }
}

fn manifest(service_id: &str, dependencies: Vec<String>) -> PackedValue {
    let evidence = evidence();
    service_manifest_value(&ServiceManifestInput {
        service_id: service_id.to_string(),
        owner_authority_ref: evidence.authority_refs[0].clone(),
        target_ref: test_ref(&format!("target-{service_id}")),
        dependencies,
        provided_assertion_refs: vec![test_ref(&format!("provided-{service_id}"))],
        restart_policy_ref: test_ref(&format!("restart-{service_id}")),
        policy_refs: evidence.policy_refs,
        resource_refs: evidence.resource_refs,
        effect_profile_refs: evidence.effect_profile_refs,
    })
    .expect("service manifest")
}

fn demand(service_id: &str, manifest_value: &PackedValue) -> PackedValue {
    service_demand_value(&ServiceDemandInput {
        demand_id: format!("demand:{service_id}"),
        service_id: service_id.to_string(),
        requester_ref: test_ref("requester"),
        manifest_ref: Some(canonical_hash(manifest_value)),
        policy_refs: vec![test_ref("policy")],
    })
    .expect("service demand")
}

/// A suite of the given records with the test evidence.
fn suite_of(manifests: Vec<PackedValue>, demands: Vec<PackedValue>, statuses: Vec<PackedValue>) -> PackedValue {
    suite_value(&SuiteInput {
        manifests,
        demands,
        statuses,
        evidence: evidence(),
    })
    .expect("suite")
}

/// The suite of one `service_id` demand with `dependencies`.
fn single_service_suite(service_id: &str, dependencies: Vec<String>) -> PackedValue {
    let service = manifest(service_id, dependencies);
    let service_demand = demand(service_id, &service);
    suite_of(vec![service], vec![service_demand], Vec::new())
}

/// A frontend and a backend that depend on each other.
fn cycle_suite() -> PackedValue {
    let frontend = manifest("svc:frontend", vec!["svc:backend".to_string()]);
    let backend = manifest("svc:backend", vec!["svc:frontend".to_string()]);
    let frontend_demand = demand("svc:frontend", &frontend);
    let backend_demand = demand("svc:backend", &backend);
    suite_of(vec![frontend, backend], vec![frontend_demand, backend_demand], Vec::new())
}

/// A backend demand whose suite, built by hand with only two checks, carries `update`d evidence.
fn missing_evidence_suite(update: impl FnOnce(&mut EvidenceInput)) -> PackedValue {
    let backend = manifest("svc:backend", Vec::new());
    let backend_demand = demand("svc:backend", &backend);
    let mut evidence = evidence();
    update(&mut evidence);
    record("service-runtime-suite-v1", vec![
        string(SERVICE_RUNTIME_SUITE_SCHEMA),
        record("manifests", vec![sequence(vec![backend])]),
        record("demands", vec![sequence(vec![backend_demand])]),
        record("statuses", vec![sequence(Vec::new())]),
        evidence_value(&evidence),
        passing_checks(&["canonical-service-runtime-suite", "explicit-startup-evidence"]),
    ])
}

fn run_with_missing_evidence(update: impl FnOnce(&mut EvidenceInput)) -> Run {
    run_suite_value(&missing_evidence_suite(update)).expect("missing evidence emits deny report")
}

fn receipt(value: &PackedValue) -> ServiceLifecycleReceipt {
    parse_service_lifecycle_receipt(value).expect("lifecycle receipt")
}

/// The two-service report with its last status dropped.
fn tampered_two_service_report(run: &Run) -> PackedValue {
    let mut report = parse_report(&run.value).expect("parse report");
    report.statuses.pop();
    report_value(ReportValueInput {
        suite_value: &run.suite_value,
        lifecycle_receipts: &report.lifecycle_receipts,
        statuses: &report.statuses,
        readiness_assertions: &report.readiness_assertions,
        replay_identities: &report.replay_identities,
        turn_contexts: &report.turn_contexts,
    })
}

/// `<service-manifest-v1 "molten.service.manifest.v1" <service-id "svc:x">>`: a manifest record
/// missing every field after the service id.
fn truncated_manifest() -> PackedValue {
    record("service-manifest-v1", vec![
        string("molten.service.manifest.v1"),
        record("service-id", vec![string("svc:x")]),
    ])
}
