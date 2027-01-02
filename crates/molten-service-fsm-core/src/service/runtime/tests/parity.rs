//! Byte parity with the `molten` shell before extraction: every report, receipt, status,
//! readiness assertion, replay identity and turn context of each scenario keeps the `blake3:` ref,
//! and every denial the message, the shell computed.

use super::goldens::*;
use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// `(label, ref or text)` rows, in capture order.
struct Capture {
    rows: Vec<(String, String)>,
}

impl Capture {
    fn row(&mut self, label: impl Into<String>, value: impl Into<String>) {
        self.rows.push((label.into(), value.into()));
    }

    fn values(&mut self, label: &str, values: &[PackedValue]) {
        for (index, value) in values.iter().enumerate() {
            self.row(format!("{label}[{index}]"), canonical_hash(value));
        }
    }

    fn run(&mut self, name: &str, run: &Run) {
        self.row(format!("{name}.suite_ref"), run.suite_ref.clone());
        self.row(format!("{name}.suite_value"), canonical_hash(&run.suite_value));
        self.row(format!("{name}.report_ref"), run.report_ref.clone());
        self.row(format!("{name}.value"), canonical_hash(&run.value));
        self.values(&format!("{name}.lifecycle_receipts"), &run.lifecycle_receipts);
        self.values(&format!("{name}.statuses"), &run.statuses);
        self.values(&format!("{name}.readiness_assertions"), &run.readiness_assertions);
        self.values(&format!("{name}.replay_identities"), &run.replay_identities);
        self.values(&format!("{name}.turn_contexts"), &run.turn_contexts);
    }

    fn suite(&mut self, name: &str, suite: &PackedValue) {
        self.run(name, &run_suite_value(suite).expect("run"));
    }

    fn denial(&mut self, label: &str, error: crate::denial::KernelError) {
        self.row(label, error.shell_display());
    }
}

fn capture_two_unit(capture: &mut Capture) -> (PackedValue, Run) {
    capture.row("test_ref(authority)", test_ref("authority"));
    capture.row("synthetic_ref(service-authority)", super::super::fixture::synthetic_ref("service-authority"));
    let two = two_unit_suite_value().expect("two");
    capture.row("two_unit_suite_value", canonical_hash(&two));
    let run = run_suite_value(&two).expect("run");
    capture.run("two_service", &run);
    capture.row("two_service.replay", format!("{:?}", replay_report(&run.value).expect("replay")));
    capture.row("two_service.summary", runtime_summary(&run.value).expect("report summary"));
    capture.row("two_service.suite_summary", runtime_summary(&two).expect("suite summary"));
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
}

fn capture_dependencies(capture: &mut Capture) {
    capture.suite("unmet_dependency", &single_unit_suite("svc:frontend", vec!["svc:backend".to_string()]));
    capture.suite("dependency_cycle", &cycle_suite());
}

fn capture_denials(capture: &mut Capture, two: &PackedValue, run: &Run) {
    let malformed = SuiteInput {
        manifests: vec![truncated_manifest()],
        demands: Vec::new(),
        statuses: Vec::new(),
        evidence: evidence(),
    };
    capture.denial("malformed_manifest.error", suite_value(&malformed).expect_err("malformed"));
    let mut bad_evidence = evidence();
    bad_evidence.authority_refs = vec!["blake3:fixture".to_string()];
    let bad_ref = SuiteInput {
        manifests: Vec::new(),
        demands: Vec::new(),
        statuses: Vec::new(),
        evidence: bad_evidence,
    };
    capture.denial("bad_ref.error", suite_value(&bad_ref).expect_err("bad ref"));
    let tampered = tampered_two_unit_report(run);
    assert_eq!(&run.suite_value, two);
    assert_ne!(tampered, run.value);
    capture.row("tampered.value", canonical_hash(&tampered));
    capture.denial("tampered.error", replay_report(&tampered).expect_err("diverge"));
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
fn every_scenario_keeps_the_shell_refs_and_denials() {
    let mut capture = Capture { rows: Vec::new() };
    let (two, run) = capture_two_unit(&mut capture);
    capture_admission_denials(&mut capture);
    capture_dependencies(&mut capture);
    capture_denials(&mut capture, &two, &run);
    capture_prestarted_and_generated(&mut capture, &run);
    let expected = GOLDENS
        .iter()
        .map(|(label, value)| ((*label).to_string(), (*value).to_string()))
        .collect::<Vec<_>>();
    let rendered = capture.rows.iter().map(|(label, value)| format!("(\"{label}\", {value:?}),")).collect::<Vec<_>>();
    assert_eq!(capture.rows, expected, "parity table:\n{}", rendered.join("\n"));
}
