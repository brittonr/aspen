//! Byte parity through the `IOValue` facade: every scenario keeps the refs and denial messages the
//! shell computed before the worker runtime moved into `molten-service-fsm-core`.
//!
//! The goldens are the kernel's own parity table, mounted here rather than copied.

#![cfg(test)]

#[path = "../../../molten-service-fsm-core/src/service/runtime/tests/goldens.rs"]
mod goldens;

use goldens::*;

use super::*;

type UnitLifecycleReceipt = crate::registry::UnitLifecycleReceipt;

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::record(label, fields)
}

fn sequence(values: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::sequence(values)
}

fn refs(values: &[String]) -> IoValue {
    molten_preserves_shell::refs_sequence(values)
}

fn hash(value: &IoValue) -> String {
    molten_preserves_shell::canonical_hash(value).expect("canonical hash")
}

fn labelled_ref(label: molten_preserves_shell::FieldLabel<'static>, text: &str) -> String {
    hash(&molten_preserves_shell::record(label.0, vec![molten_preserves_shell::string(text)]))
}

fn test_ref(text: &str) -> String {
    labelled_ref(molten_preserves_shell::FieldLabel("service-runtime-test-ref"), text)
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

fn manifest(service_id: &str, dependencies: Vec<String>) -> IoValue {
    let evidence = evidence();
    crate::registry::unit_manifest_value(&crate::registry::UnitManifestInput {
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

fn demand(service_id: &str, manifest_value: &IoValue) -> IoValue {
    crate::registry::unit_demand_value(&crate::registry::UnitDemandInput {
        demand_id: format!("demand:{service_id}"),
        service_id: service_id.to_string(),
        requester_ref: test_ref("requester"),
        manifest_ref: Some(hash(manifest_value)),
        policy_refs: vec![test_ref("policy")],
    })
    .expect("service demand")
}

fn suite_of(manifests: Vec<IoValue>, demands: Vec<IoValue>, statuses: Vec<IoValue>) -> IoValue {
    suite_value(&SuiteInput {
        manifests,
        demands,
        statuses,
        evidence: evidence(),
    })
    .expect("suite")
}

fn single_unit_suite(service_id: &str, dependencies: Vec<String>) -> IoValue {
    let service = manifest(service_id, dependencies);
    let service_demand = demand(service_id, &service);
    suite_of(vec![service], vec![service_demand], Vec::new())
}

fn cycle_suite() -> IoValue {
    let frontend = manifest("svc:frontend", vec!["svc:backend".to_string()]);
    let backend = manifest("svc:backend", vec!["svc:frontend".to_string()]);
    let frontend_demand = demand("svc:frontend", &frontend);
    let backend_demand = demand("svc:backend", &backend);
    suite_of(vec![frontend, backend], vec![frontend_demand, backend_demand], Vec::new())
}

/// The shell rendering of the kernel's suite evidence record.
fn evidence_value(evidence: &EvidenceInput) -> IoValue {
    let scheduler = molten_preserves_shell::optional_ref_value(evidence.scheduler_ref.as_deref());
    record("evidence", vec![
        record("authority", vec![refs(&evidence.authority_refs)]),
        record("policy", vec![refs(&evidence.policy_refs)]),
        record("resource", vec![refs(&evidence.resource_refs)]),
        record("effect-profile", vec![refs(&evidence.effect_profile_refs)]),
        record("source-gate", vec![refs(&evidence.source_gate_refs)]),
        record("scheduler", vec![scheduler]),
        record("effect-log", vec![refs(&evidence.effect_log_refs)]),
    ])
}

/// A backend demand whose suite, built by hand with only two checks, carries `update`d evidence.
fn run_with_missing_evidence(update: impl FnOnce(&mut EvidenceInput)) -> Run {
    let backend = manifest("svc:backend", Vec::new());
    let backend_demand = demand("svc:backend", &backend);
    let mut evidence = evidence();
    update(&mut evidence);
    let suite = record("service-runtime-suite-v1", vec![
        molten_preserves_shell::string(molten_preserves_shell::SERVICE_RUNTIME_SUITE_SCHEMA),
        record("manifests", vec![sequence(vec![backend])]),
        record("demands", vec![sequence(vec![backend_demand])]),
        record("statuses", vec![sequence(Vec::new())]),
        evidence_value(&evidence),
        molten_preserves_shell::checks_value(&[
            ("canonical-service-runtime-suite", "pass"),
            ("explicit-startup-evidence", "pass"),
        ]),
    ]);
    run_suite_value(&suite).expect("missing evidence emits deny report")
}

fn receipt(value: &IoValue) -> UnitLifecycleReceipt {
    crate::registry::parse_unit_lifecycle_receipt(value).expect("lifecycle receipt")
}

#[derive(Default)]
struct Capture {
    rows: Vec<(String, String)>,
}

impl Capture {
    fn row(&mut self, label: impl Into<String>, value: impl Into<String>) {
        self.rows.push((label.into(), value.into()));
    }

    fn values(&mut self, label: &str, values: &[IoValue]) {
        for (index, value) in values.iter().enumerate() {
            self.row(format!("{label}[{index}]"), hash(value));
        }
    }

    fn run(&mut self, name: &str, run: &Run) {
        self.row(format!("{name}.suite_ref"), run.suite_ref.clone());
        self.row(format!("{name}.suite_value"), hash(&run.suite_value));
        self.row(format!("{name}.report_ref"), run.report_ref.clone());
        self.row(format!("{name}.value"), hash(&run.value));
        self.values(&format!("{name}.lifecycle_receipts"), &run.lifecycle_receipts);
        self.values(&format!("{name}.statuses"), &run.statuses);
        self.values(&format!("{name}.readiness_assertions"), &run.readiness_assertions);
        self.values(&format!("{name}.replay_identities"), &run.replay_identities);
        self.values(&format!("{name}.turn_contexts"), &run.turn_contexts);
    }

    fn suite(&mut self, name: &str, suite: &IoValue) {
        self.run(name, &run_suite_value(suite).expect("run"));
    }
}

fn capture_two_unit(capture: &mut Capture) -> (IoValue, Run) {
    capture.row("test_ref(authority)", test_ref("authority"));
    capture.row(
        "synthetic_ref(service-authority)",
        labelled_ref(molten_preserves_shell::FieldLabel("service-runtime-fixture-ref"), "service-authority"),
    );
    let two = two_unit_suite_value().expect("two");
    capture.row("two_unit_suite_value", hash(&two));
    let run = run_suite_value(&two).expect("run");
    capture.run("two_service", &run);
    capture.row("two_service.replay", format!("{:?}", replay_report(&run.value).expect("replay")));
    capture.row("two_service.summary", summary(&run.value).expect("report summary"));
    capture.row("two_service.suite_summary", summary(&two).expect("suite summary"));
    let is_round_trip = parse_report(&run.value).expect("parse") == run;
    capture.row("two_service.parse_report_eq", is_round_trip.to_string());
    (two, run)
}

fn capture_admission_denials(capture: &mut Capture) {
    capture.run("missing_authority", &run_with_missing_evidence(|evidence| evidence.authority_refs.clear()));
    capture.run("missing_source_gate", &run_with_missing_evidence(|evidence| evidence.source_gate_refs.clear()));
    let all_missing = run_with_missing_evidence(|evidence| {
        evidence.authority_refs.clear();
        evidence.policy_refs.clear();
        evidence.resource_refs.clear();
        evidence.effect_profile_refs.clear();
        evidence.source_gate_refs.clear();
        evidence.scheduler_ref = None;
    });
    capture.run("missing_all", &all_missing);
    capture.row("missing_all.diagnostics", format!("{:?}", receipt(&all_missing.lifecycle_receipts[0]).diagnostics));
    capture.suite("unmet_dependency", &single_unit_suite("svc:frontend", vec!["svc:backend".to_string()]));
    capture.suite("dependency_cycle", &cycle_suite());
}

fn capture_denials(capture: &mut Capture, two: &IoValue, run: &Run) {
    let before = capture.rows.len();
    let malformed = molten_preserves_shell::parse_text(
        "<service-manifest-v1 \"molten.service.manifest.v1\" <service-id \"svc:x\">>",
    )
    .expect("malformed manifest shape parses");
    let malformed_suite = SuiteInput {
        manifests: vec![malformed],
        demands: Vec::new(),
        statuses: Vec::new(),
        evidence: evidence(),
    };
    capture.row("malformed_manifest.error", suite_value(&malformed_suite).expect_err("malformed").to_string());
    let mut bad_evidence = evidence();
    bad_evidence.authority_refs = vec!["blake3:fixture".to_string()];
    let bad_ref = SuiteInput {
        manifests: Vec::new(),
        demands: Vec::new(),
        statuses: Vec::new(),
        evidence: bad_evidence,
    };
    capture.row("bad_ref.error", suite_value(&bad_ref).expect_err("bad ref").to_string());
    let tampered = tampered_report(two, run);
    capture.row("tampered.value", hash(&tampered));
    capture.row("tampered.error", replay_report(&tampered).expect_err("diverge").to_string());
    assert!(!run.statuses.is_empty());
    assert_eq!(capture.rows.len(), before + 4);
}

/// The report of `run` with its last status dropped, rebuilt with the shell's builders.
fn tampered_report(two: &IoValue, run: &Run) -> IoValue {
    let mut statuses = run.statuses.clone();
    statuses.pop();
    record("service-runtime-report-v1", vec![
        molten_preserves_shell::string(molten_preserves_shell::SERVICE_RUNTIME_REPORT_SCHEMA),
        record("suite", vec![two.clone()]),
        record("lifecycle", vec![sequence(run.lifecycle_receipts.clone())]),
        record("statuses", vec![sequence(statuses)]),
        record("readiness", vec![sequence(run.readiness_assertions.clone())]),
        record("replay-identities", vec![sequence(run.replay_identities.clone())]),
        record("turn-contexts", vec![sequence(run.turn_contexts.clone())]),
        molten_preserves_shell::checks_value(&[
            ("canonical-service-runtime-report", "pass"),
            ("replayable-suite-embedded", "pass"),
            ("no-text-evidence", "pass"),
            ("side-effects-recorded", "pass"),
        ]),
    ])
}

fn capture_prestarted_and_generated(capture: &mut Capture, run: &Run) {
    let frontend = manifest("svc:frontend", vec!["svc:backend".to_string()]);
    let frontend_demand = demand("svc:frontend", &frontend);
    capture.suite(
        "prestarted_dependency",
        &suite_of(vec![frontend], vec![frontend_demand], vec![run.statuses[0].clone()]),
    );
    for count in 0..4_usize {
        let dependencies = (0..count).map(|index| format!("svc:dep-{index}")).collect();
        capture.suite(&format!("generated_{count}"), &single_unit_suite("svc:generated", dependencies));
    }
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn every_scenario_keeps_the_expected_refs_and_denials_through_the_facade() {
    let mut capture = Capture::default();
    let (two, run) = capture_two_unit(&mut capture);
    capture_admission_denials(&mut capture);
    capture_denials(&mut capture, &two, &run);
    capture_prestarted_and_generated(&mut capture, &run);
    let expected = GOLDENS
        .iter()
        .map(|(label, value)| ((*label).to_string(), (*value).to_string()))
        .collect::<Vec<_>>();
    let rendered = capture.rows.iter().map(|(label, value)| format!("(\"{label}\", {value:?}),")).collect::<Vec<_>>();
    assert_eq!(capture.rows, expected, "parity table:\n{}", rendered.join("\n"));
}
