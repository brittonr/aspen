//! Byte parity of the kernel's boundary-coverage gate, evidence matrix and CI test-run receipt with
//! the values the shell built with the rail's `IOValue` builders before the extraction. Each
//! `rail_*` builder transcribes the shell encoder at `bf7851dcd`; `receipts` covers
//! the other receipts.
// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]

use super::*;

/// The caveats as the shell spelled them at `bf7851dcd`.
pub(super) const RAIL_EVIDENCE_ONLY: &str = "receipt is evidence-only and does not grant authority, policy, provenance, resource, transport, source-gate, retention, destructive-operation, deployment, or release trust";
pub(super) const RAIL_DIAGNOSTIC_VIEW: &str =
    "rendered text, JUnit, JSON, markdown, and terminal output are diagnostic views over canonical artifacts";

pub(super) fn rail_record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    molten_preserves_shell::record(label, fields)
}

pub(super) fn field(label: &'static str) -> molten_preserves_shell::FieldLabel<'static> {
    molten_preserves_shell::FieldLabel(label)
}

pub(super) fn text(label: molten_preserves_shell::FieldLabel<'static>, value: &str) -> IoValue {
    rail_record(label.0, vec![molten_preserves_shell::string(value)])
}

pub(super) fn items(label: &'static str, values: Vec<IoValue>) -> IoValue {
    rail_record(label, vec![molten_preserves_shell::sequence(values)])
}

pub(super) fn texts(label: &'static str, values: &[impl AsRef<str>]) -> IoValue {
    items(label, values.iter().map(molten_preserves_shell::string).collect())
}

pub(super) fn flag(label: &'static str, value: bool) -> IoValue {
    rail_record(label, vec![molten_preserves_shell::bool_value(
        molten_preserves_shell::BooleanAtom::from(value),
    )])
}

pub(super) fn assert_parity(kernel: &IoValue, kernel_ref: &str, rail: &IoValue) {
    assert_eq!(
        molten_preserves_shell::canonical_bytes(kernel).expect("kernel bytes"),
        molten_preserves_shell::canonical_bytes(rail).expect("rail bytes")
    );
    assert_eq!(kernel_ref, molten_preserves_shell::canonical_hash(rail).expect("rail ref"));
}

fn rail_boundary_gate(input: &BoundaryCoverageGateInput, gate: &BoundaryCoverageGate) -> IoValue {
    assert!(!input.report_ref.is_empty());
    assert!(!gate.decision.is_empty());
    let required = |item: &BoundaryRequirementInput| {
        rail_record("boundary-requirement", vec![
            text(field("class"), &item.class),
            text(field("polarity"), &item.polarity),
            text(field("requirement"), &item.requirement_id),
        ])
    };
    let observed = |item: &BoundaryObservationInput| {
        rail_record("boundary-observation", vec![
            text(field("class"), &item.class),
            text(field("polarity"), &item.polarity),
            text(field("requirement"), &item.requirement_id),
            text(field("evidence-ref"), &item.evidence_ref),
        ])
    };
    let exemption = |item: &BoundaryCoverageExemptionInput| {
        rail_record("boundary-exemption", vec![
            text(field("class"), &item.class),
            text(field("reason"), &item.reason),
            text(field("evidence-ref"), &item.evidence_ref),
            text(field("scope"), &item.scope),
            text(field("caveat"), &item.caveat),
        ])
    };
    rail_record("boundary-coverage-gate-v1", vec![
        molten_preserves_shell::string("molten.testing.boundary-coverage-gate.v1"),
        text(field("decision"), &gate.decision),
        text(field("report-ref"), &input.report_ref),
        text(field("suite-ref"), &input.suite_ref),
        items("required", input.required.iter().map(required).collect()),
        items("observed", input.observed.iter().map(observed).collect()),
        texts("observed-classes", &gate.observed_classes),
        texts("missing", &gate.missing_classes),
        items("exemptions", input.exemptions.iter().map(exemption).collect()),
        texts("diagnostics", &gate.diagnostics),
        texts("caveats", &[RAIL_EVIDENCE_ONLY, RAIL_DIAGNOSTIC_VIEW]),
    ])
}

#[test]
fn boundary_coverage_gate_bytes_match_the_rail_encoding() {
    let boundary = |class: &str, polarity: &str| BoundaryObservationInput {
        class: class.to_string(),
        polarity: polarity.to_string(),
        requirement_id: REQUIREMENT_ID.to_string(),
        evidence_ref: local_ref(class),
    };
    let observed = vec![boundary("policy-pass", "positive"), boundary("unsupported", "positive")];
    let input = BoundaryCoverageGateInput {
        report_ref: local_ref("report"),
        suite_ref: local_ref("suite"),
        required: vec![BoundaryRequirementInput {
            class: "policy-denial".to_string(),
            polarity: "negative".to_string(),
            requirement_id: REQUIREMENT_ID.to_string(),
        }],
        observed,
        exemptions: vec![BoundaryCoverageExemptionInput {
            class: "policy-denial".to_string(),
            reason: "vm-unavailable".to_string(),
            evidence_ref: "missing".to_string(),
            scope: "local".to_string(),
            caveat: "pass".to_string(),
        }],
    };
    let gate = build_boundary_coverage_gate(&input).expect("boundary gate");
    assert_eq!(gate.decision, DECISION_DENY);
    assert_parity(&gate.value, &gate.gate_ref, &rail_boundary_gate(&input, &gate));
}

fn rail_evidence_matrix(input: &MatrixInput, manifest: &MatrixManifest) -> IoValue {
    assert!(!manifest.decision.is_empty());
    assert!(!input.entries.is_empty());
    let entry = |item: &MatrixEntryInput| {
        rail_record("entry", vec![
            text(field("requirement"), &item.requirement_id),
            text(field("coverage-kind"), &item.coverage_kind),
            text(field("evidence-scope"), &item.evidence_scope),
            text(field("target"), &item.target),
            text(field("command"), &item.command),
            texts("artifact-refs", &item.artifact_refs),
            text(field("receipt-ref"), item.receipt_ref.as_deref().unwrap_or("none")),
            texts("caveats", &item.caveats),
        ])
    };
    let exemption = |item: &MatrixExemptionInput| {
        rail_record("exemption", vec![
            text(field("requirement"), &item.requirement_id),
            text(field("reason"), &item.reason),
            text(field("evidence-ref"), &item.evidence_ref),
            text(field("scope"), &item.scope),
            text(field("review-note"), &item.review_note),
        ])
    };
    rail_record("evidence-matrix-v1", vec![
        molten_preserves_shell::string("molten.testing.evidence-matrix.v1"),
        text(field("decision"), &manifest.decision),
        items("entries", input.entries.iter().map(entry).collect()),
        items("exemptions", input.exemptions.iter().map(exemption).collect()),
        texts("missing-positive", &manifest.missing_positive),
        texts("missing-negative", &manifest.missing_negative),
        texts("diagnostics", &manifest.diagnostics),
        texts("caveats", &[RAIL_EVIDENCE_ONLY, RAIL_DIAGNOSTIC_VIEW]),
    ])
}

#[test]
fn evidence_matrix_manifest_bytes_match_the_rail_encoding() {
    let mut unreceipted = matrix_entry(MatrixEntrySpec {
        id: SECOND_REQUIREMENT_ID,
        kind: "positive",
    });
    unreceipted.receipt_ref = None;
    let input = MatrixInput {
        requirements: vec![
            requirement(REQUIREMENT_ID, true),
            requirement(SECOND_REQUIREMENT_ID, true),
        ],
        entries: vec![
            matrix_entry(MatrixEntrySpec {
                id: REQUIREMENT_ID,
                kind: "positive",
            }),
            matrix_entry(MatrixEntrySpec {
                id: REQUIREMENT_ID,
                kind: "negative",
            }),
            unreceipted,
        ],
        exemptions: vec![MatrixExemptionInput {
            requirement_id: SECOND_REQUIREMENT_ID.to_string(),
            reason: "documentation-only".to_string(),
            evidence_ref: local_ref("exemption"),
            scope: "docs".to_string(),
            review_note: "reviewed".to_string(),
        }],
    };
    let manifest = build_matrix_manifest(&input).expect("evidence matrix");
    assert_parity(&manifest.value, &manifest.manifest_ref, &rail_evidence_matrix(&input, &manifest));
}

#[test]
fn ci_test_run_receipt_bytes_match_the_rail_encoding() {
    let count = |label: &'static str, value: u64| rail_record(label, vec![IoValue::new(value)]);
    for failed in [SKIP_COUNT, FAIL_COUNT] {
        let input = CiTestRunInput {
            source_ref: local_ref("source"),
            profile_id: "ci".to_string(),
            command_surface: "cargo nextest run --profile ci".to_string(),
            nextest_config_ref: local_ref("nextest"),
            cargo_metadata_ref: local_ref("cargo"),
            binaries_metadata_ref: local_ref("binaries"),
            junit_ref: local_ref("junit"),
            counts: CiTestCounts {
                total: PASS_COUNT,
                passed: PASS_COUNT - failed,
                failed,
                skipped: SKIP_COUNT,
            },
            decision: DECISION_PASS.to_string(),
            diagnostics: Vec::new(),
            caveats: vec![RAIL_EVIDENCE_ONLY.to_string()],
        };
        let receipt = build_ci_test_run_receipt(&input).expect("ci receipt");
        let rail = rail_record("ci-test-run-receipt-v1", vec![
            molten_preserves_shell::string("molten.testing.ci-test-run-receipt.v1"),
            text(field("decision"), &receipt.decision),
            text(field("source-ref"), &input.source_ref),
            text(field("profile-id"), &input.profile_id),
            text(field("command-surface"), &input.command_surface),
            text(field("nextest-config-ref"), &input.nextest_config_ref),
            text(field("cargo-metadata-ref"), &input.cargo_metadata_ref),
            text(field("binaries-metadata-ref"), &input.binaries_metadata_ref),
            text(field("junit-ref"), &input.junit_ref),
            rail_record("counts", vec![
                count("total", input.counts.total),
                count("passed", input.counts.passed),
                count("failed", input.counts.failed),
                count("skipped", input.counts.skipped),
            ]),
            texts("diagnostics", &receipt.diagnostics),
            texts("caveats", &input.caveats),
        ]);
        assert_parity(&receipt.value, &receipt.receipt_ref, &rail);
    }
}
