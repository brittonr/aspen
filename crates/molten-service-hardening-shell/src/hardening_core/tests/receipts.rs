//! Byte parity of the kernel's tamper matrix, Hegel counterexample fixture and promotion record,
//! replay-smoke gate, nextest profile matrix and CLI receipt-first gate with the values the shell
//! built with the rail's `IOValue` builders before the extraction. Each `rail_*` builder
//! transcribes the shell encoder at `bf7851dcd`.
// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]

use super::gates::*;
use super::*;

fn schema(value: &str) -> IoValue {
    molten_preserves_shell::string(value)
}

#[test]
fn tamper_matrix_bytes_match_the_rail_encoding() {
    let mut cases = all_tamper_cases("release-bundle");
    cases[0].decision = DECISION_PASS.to_string();
    cases[0].pass_evidence_ref = Some(local_ref("bad-pass"));
    let input = TamperMatrixInput {
        subject_ref: local_ref("subject"),
        families: vec![TamperFamilyInput {
            family: "release-bundle".to_string(),
            control_ref: local_ref("control"),
            parser: "parse_release".to_string(),
            gate: "verify_release".to_string(),
        }],
        cases,
    };
    let matrix = build_tamper_matrix(&input).expect("tamper matrix");
    let family = |item: &TamperFamilyInput| {
        rail_record("family", vec![
            text(field("family"), &item.family),
            text(field("control-ref"), &item.control_ref),
            text(field("parser"), &item.parser),
            text(field("gate"), &item.gate),
        ])
    };
    let case = |item: &TamperCaseInput| {
        rail_record("case", vec![
            text(field("family"), &item.family),
            text(field("mutation"), &item.mutation),
            text(field("fixture-ref"), &item.fixture_ref),
            text(field("expected-diagnostic"), &item.expected_diagnostic),
            text(field("decision"), &item.decision),
            text(field("pass-evidence-ref"), item.pass_evidence_ref.as_deref().unwrap_or("none")),
        ])
    };
    let rail = rail_record("tamper-negative-matrix-v1", vec![
        schema("molten.testing.tamper-negative-matrix.v1"),
        text(field("decision"), &matrix.decision),
        text(field("subject"), &input.subject_ref),
        items("families", input.families.iter().map(family).collect()),
        items("cases", input.cases.iter().map(case).collect()),
        texts("diagnostics", &matrix.diagnostics),
        texts("caveats", &[RAIL_EVIDENCE_ONLY]),
    ]);
    assert_parity(&matrix.value, &matrix.matrix_ref, &rail);
}

#[test]
fn hegel_counterexample_fixture_bytes_match_the_rail_encoding() {
    let input = HegelCounterexampleInput {
        property_id: "property:roundtrip".to_string(),
        requirement_ids: vec![REQUIREMENT_ID.to_string()],
        generator_profile_ref: local_ref("generator"),
        generation_seed: "seed-1".to_string(),
        shrink_path: vec!["remove-field".to_string()],
        shrunk_input_ref: local_ref("input"),
        replay_identity_ref: local_ref("replay"),
        trace_refs: vec![local_ref("trace")],
        receipt_refs: vec![local_ref("receipt")],
        diagnostics: vec!["expected-failure".to_string()],
        confidentiality: "redacted".to_string(),
    };
    let fixture = build_hegel_counterexample_fixture(&input).expect("hegel fixture");
    let rail = rail_record("hegel-counterexample-fixture-v1", vec![
        schema("molten.testing.hegel-counterexample-fixture.v1"),
        text(field("decision"), &fixture.decision),
        text(field("property-id"), &input.property_id),
        texts("requirements", &input.requirement_ids),
        text(field("generator-profile-ref"), &input.generator_profile_ref),
        text(field("generation-seed"), &input.generation_seed),
        texts("shrink-path", &input.shrink_path),
        text(field("shrunk-input-ref"), &input.shrunk_input_ref),
        text(field("replay-identity-ref"), &input.replay_identity_ref),
        texts("trace-refs", &input.trace_refs),
        texts("receipt-refs", &input.receipt_refs),
        text(field("confidentiality"), &input.confidentiality),
        texts("diagnostics", &fixture.diagnostics),
        texts("caveats", &[RAIL_EVIDENCE_ONLY]),
    ]);
    assert_parity(&fixture.value, &fixture.fixture_ref, &rail);
}

#[test]
fn hegel_promotion_record_bytes_match_the_rail_encoding() {
    for status in ["regression-pass", "pending"] {
        let input = HegelPromotionInput {
            source_fixture_ref: local_ref("source"),
            new_suite_entry_ref: local_ref("suite"),
            review_ref: local_ref("review"),
            property_id: "property:roundtrip".to_string(),
            reason: "fixed-bug".to_string(),
            status: status.to_string(),
        };
        let promotion = build_hegel_promotion_record(&input).expect("promotion");
        let rail = rail_record("hegel-counterexample-promotion-v1", vec![
            schema("molten.testing.hegel-counterexample-promotion.v1"),
            text(field("decision"), &promotion.decision),
            text(field("source-fixture-ref"), &input.source_fixture_ref),
            text(field("new-suite-entry-ref"), &input.new_suite_entry_ref),
            text(field("review-ref"), &input.review_ref),
            text(field("property-id"), &input.property_id),
            text(field("reason"), &input.reason),
            text(field("status"), &input.status),
            texts("diagnostics", &promotion.diagnostics),
        ]);
        assert_parity(&promotion.value, &promotion.receipt_ref, &rail);
    }
}

#[test]
fn replay_smoke_gate_bytes_match_the_rail_encoding() {
    let mut replay = replay_run(ReplayRunSpec {
        role: "replay",
        label: "same",
    });
    replay.effect_log_ref = local_ref("changed-effect");
    replay.diagnostics = vec!["effect-drift".to_string()];
    let input = ReplaySmokeInput {
        suite_id: "suite:deterministic".to_string(),
        eligibility: "deterministic".to_string(),
        runs: vec![
            replay_run(ReplayRunSpec {
                role: "fresh",
                label: "same",
            }),
            replay,
            replay_run(ReplayRunSpec {
                role: "fresh-rerun",
                label: "same",
            }),
        ],
        variance: vec!["temporary-root".to_string()],
        diagnostic_caveats: vec!["diagnostic".to_string()],
    };
    let gate = build_replay_smoke_gate(&input).expect("replay smoke");
    let run = |item: &ReplaySmokeRunInput| {
        rail_record("run", vec![
            text(field("role"), &item.role),
            text(field("report-ref"), &item.report_ref),
            text(field("final-state-ref"), &item.final_state_ref),
            text(field("effect-log-ref"), &item.effect_log_ref),
            text(field("trace-ref"), &item.trace_ref),
            texts("diagnostics", &item.diagnostics),
        ])
    };
    let rail = rail_record("replay-smoke-gate-v1", vec![
        schema("molten.testing.replay-smoke-gate.v1"),
        text(field("decision"), &gate.decision),
        text(field("suite-id"), &input.suite_id),
        text(field("eligibility"), &input.eligibility),
        items("runs", input.runs.iter().map(run).collect()),
        texts("variance", &input.variance),
        texts("diagnostic-caveats", &input.diagnostic_caveats),
        texts("diagnostics", &gate.diagnostics),
        texts("caveats", &[RAIL_EVIDENCE_ONLY, RAIL_DIAGNOSTIC_VIEW]),
    ]);
    assert_parity(&gate.value, &gate.gate_ref, &rail);
}

fn rail_profile(item: &SemanticProfileInput) -> IoValue {
    rail_record("profile", vec![
        text(field("profile-id"), &item.profile_id),
        text(field("evidence-scope"), &item.evidence_scope),
        text(field("command-surface"), &item.command_surface),
        text(field("filter-expression"), &item.filter_expression),
        text(field("retry-policy"), &item.retry_policy),
        texts("expected-artifacts", &item.expected_artifacts),
        text(field("expected-junit-path"), &item.expected_junit_path),
        text(field("cost-class"), &item.cost_class),
        texts("caveats", &item.caveats),
        texts("excluded-partitions", &item.excluded_partitions),
        flag("platform-required", item.platform_required),
        flag("platform-available", item.platform_available),
    ])
}

#[test]
fn nextest_profile_matrix_bytes_match_the_rail_encoding() {
    let input = NextestProfileMatrixInput {
        profiles: reviewed_nextest_profile_rows(),
    };
    let matrix = build_nextest_profile_matrix(&input).expect("profile matrix");
    let rail = rail_record("nextest-profile-matrix-v1", vec![
        schema("molten.testing.nextest-profile-matrix.v1"),
        text(field("decision"), &matrix.decision),
        items("profiles", input.profiles.iter().map(rail_profile).collect()),
        texts("diagnostics", &matrix.diagnostics),
        texts("caveats", &[RAIL_EVIDENCE_ONLY, RAIL_DIAGNOSTIC_VIEW]),
    ]);
    assert_parity(&matrix.value, &matrix.matrix_ref, &rail);
}

#[test]
fn cli_receipt_first_gate_bytes_match_the_rail_encoding() {
    for (negative_case, failure_artifact_ref) in [(false, None), (true, Some(local_ref("failure")))] {
        let input = CliReceiptFirstInput {
            command: "molten test gate check".to_string(),
            evidence_bearing: true,
            canonical_artifact_refs: vec![local_ref("gate-receipt")],
            rendered_output_kinds: vec!["stdout".to_string()],
            negative_case,
            failure_artifact_ref,
            diagnostics: Vec::new(),
        };
        let gate = build_cli_receipt_first_gate(&input).expect("cli gate");
        let rail = rail_record("cli-receipt-first-gate-v1", vec![
            schema("molten.testing.cli-receipt-first-gate.v1"),
            text(field("decision"), &gate.decision),
            text(field("command"), &input.command),
            flag("evidence-bearing", input.evidence_bearing),
            texts("canonical-artifacts", &input.canonical_artifact_refs),
            texts("rendered-output-kinds", &input.rendered_output_kinds),
            flag("negative-case", input.negative_case),
            text(field("failure-artifact-ref"), input.failure_artifact_ref.as_deref().unwrap_or("none")),
            texts("diagnostics", &gate.diagnostics),
            texts("caveats", &[RAIL_DIAGNOSTIC_VIEW, RAIL_EVIDENCE_ONLY]),
        ]);
        assert_parity(&gate.value, &gate.gate_ref, &rail);
    }
}
