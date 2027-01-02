//! Byte parity of the kernel's traceability manifest and gate with the values the shell built with
//! the rail's `IOValue` builders before the extraction. Each `rail_*` builder transcribes the shell
//! encoder at `bf7851dcd`.
// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]

use super::*;

pub(super) fn strings(values: &[String]) -> IoValue {
    sequence(values.iter().map(string).collect())
}

pub(super) fn optional(value: Option<&str>) -> IoValue {
    value.map_or_else(|| record("none", Vec::new()), |value| record("some", vec![string(value)]))
}

fn check(name: molten_preserves_shell::FieldLabel<'_>, state: &str) -> IoValue {
    record("check", vec![string(name.0), string(state)])
}

fn status(is_passing: bool) -> &'static str {
    if is_passing { "pass" } else { "deny" }
}

fn flag(value: bool) -> IoValue {
    molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(value))
}

pub(super) fn assert_same_bytes(kernel: &IoValue, rail: &IoValue) {
    assert_eq!(
        molten_preserves_shell::canonical_bytes(kernel).expect("kernel bytes"),
        molten_preserves_shell::canonical_bytes(rail).expect("rail bytes")
    );
}

fn rail_artifact(item: &VerificationArtifact) -> IoValue {
    record("evidence", vec![
        record("target", vec![string(&item.target)]),
        record("command", vec![string(&item.command)]),
        record("artifact", vec![string(&item.artifact_ref)]),
        record("artifacts", vec![strings(&item.artifact_refs)]),
        record("target-exists", vec![flag(item.target_exists)]),
        record("artifact-present", vec![flag(item.artifact_present)]),
        record("source", vec![string(&item.source)]),
        record("receipt", vec![optional(item.receipt_ref.as_deref())]),
        record("expected-decision", vec![string(&item.expected_decision)]),
    ])
}

fn rail_entry(entry: &TraceabilityEntry) -> IoValue {
    record("entry", vec![
        record("requirement", vec![string(&entry.requirement_id)]),
        record("source", vec![string(&entry.source)]),
        record("kind", vec![string(&entry.kind)]),
        record("changed", vec![flag(entry.changed)]),
        record("status", vec![string(&entry.status)]),
        record("positive", vec![sequence(entry.positive.iter().map(rail_artifact).collect())]),
        record("negative", vec![sequence(entry.negative.iter().map(rail_artifact).collect())]),
        record("exemption", vec![entry.exemption.as_ref().map_or_else(
            || record("none", Vec::new()),
            |value| {
                record("some", vec![
                    record("class", vec![string(&value.class)]),
                    record("evidence", vec![string(&value.evidence)]),
                ])
            },
        )]),
        record("diagnostics", vec![strings(&entry.diagnostics)]),
    ])
}

fn rail_summary(summary: &TraceabilitySummary) -> IoValue {
    record("summary", vec![
        record("covered", vec![strings(&summary.covered)]),
        record("exempt", vec![strings(&summary.exempt)]),
        record("missing-positive", vec![strings(&summary.missing_positive)]),
        record("missing-negative", vec![strings(&summary.missing_negative)]),
        record("stale-reference", vec![strings(&summary.stale_reference)]),
        record("unsupported", vec![strings(&summary.unsupported)]),
        record("compatibility-only", vec![strings(&summary.compatibility_only)]),
    ])
}

fn rail_manifest(manifest: &TraceabilityManifest, require_receipt_backed: bool) -> IoValue {
    record("requirement-traceability-manifest-v1", vec![
        string("molten.testing.requirement-traceability.manifest.v1"),
        record("decision", vec![string(&manifest.decision)]),
        record("entries", vec![sequence(manifest.entries.iter().map(rail_entry).collect())]),
        record("summary", vec![rail_summary(&manifest.summary)]),
        record("policy", vec![record("receipt-backed-required", vec![flag(require_receipt_backed)])]),
        record("checks", vec![sequence(vec![
            check(molten_preserves_shell::FieldLabel("requirements-enumerated"), status(!manifest.entries.is_empty())),
            check(molten_preserves_shell::FieldLabel("positive-and-negative-required"), "pass"),
            check(molten_preserves_shell::FieldLabel("stale-references-fail-closed"), "pass"),
            check(molten_preserves_shell::FieldLabel("raw-coverage-claims-labeled"), "pass"),
            check(molten_preserves_shell::FieldLabel("receipt-backed-policy-explicit"), "pass"),
        ])]),
    ])
}

fn rail_gate(manifest: &TraceabilityManifest) -> IoValue {
    record("requirement-traceability-gate-v1", vec![
        string("molten.testing.requirement-traceability.gate.v1"),
        record("decision", vec![string(&manifest.decision)]),
        record("manifest", vec![string(&manifest.manifest_ref)]),
        record("summary", vec![rail_summary(&manifest.summary)]),
        record("checks", vec![sequence(vec![
            check(
                molten_preserves_shell::FieldLabel("positive-coverage-recorded"),
                status(manifest.summary.missing_positive.is_empty()),
            ),
            check(
                molten_preserves_shell::FieldLabel("negative-coverage-recorded"),
                status(manifest.summary.missing_negative.is_empty()),
            ),
            check(
                molten_preserves_shell::FieldLabel("stale-references-denied"),
                status(manifest.summary.stale_reference.is_empty()),
            ),
            check(molten_preserves_shell::FieldLabel("raw-coverage-claims-labeled"), "pass"),
            check(molten_preserves_shell::FieldLabel("documentation-exemptions-explicit"), "pass"),
        ])]),
    ])
}

fn assert_manifest_and_gate_parity(input: &TraceabilityInput, decision: &str) {
    let manifest = build_traceability_manifest(input).expect("traceability manifest");
    assert_eq!(manifest.decision, decision);
    let rail = rail_manifest(&manifest, input.require_receipt_backed);
    assert_same_bytes(&manifest.value, &rail);
    assert_eq!(manifest.manifest_ref, molten_preserves_shell::canonical_hash(&rail).expect("rail ref"));
    let gate = traceability_gate_value(&manifest).expect("traceability gate");
    assert_same_bytes(&gate, &rail_gate(&manifest));
}

#[test]
fn receipt_backed_traceability_manifest_and_gate_bytes_match_the_rail_encoding() {
    let positive = build_verification_run_receipt(&receipt_input(ReceiptInputSpec {
        requirement_id: REQUIREMENT_ID,
        coverage_kind: "positive",
        label: "positive",
        exit_status: 0,
    }))
    .expect("positive receipt");
    let negative = build_verification_run_receipt(&receipt_input(ReceiptInputSpec {
        requirement_id: REQUIREMENT_ID,
        coverage_kind: "negative",
        label: "negative",
        exit_status: 1,
    }))
    .expect("negative receipt");
    let coverage = coverage_from_verification_receipts(&[positive, negative].map(|receipt| ReceiptCoverageSource {
        value: receipt.value,
        target_exists: true,
    }))
    .expect("receipt coverage");
    let input = TraceabilityInput {
        requirements: vec![requirement(RequirementSpec {
            id: REQUIREMENT_ID,
            kind: "evidence",
            changed: true,
        })],
        coverage,
        require_receipt_backed: true,
    };
    assert_manifest_and_gate_parity(&input, "pass");
}

/// A denied manifest: compatibility evidence with a missing artifact, a documentation exemption and
/// stale coverage for a deleted requirement.
#[test]
fn denied_traceability_manifest_and_gate_bytes_match_the_rail_encoding() {
    let docs_id = "molten.testing.trace.docs";
    let mut missing = artifact("missing-artifact");
    missing.artifact_present = false;
    let input = TraceabilityInput {
        requirements: vec![
            requirement(RequirementSpec {
                id: REQUIREMENT_ID,
                kind: "evidence",
                changed: true,
            }),
            requirement(RequirementSpec {
                id: docs_id,
                kind: "documentation",
                changed: true,
            }),
        ],
        coverage: vec![
            CoverageInput {
                requirement_id: REQUIREMENT_ID.to_string(),
                positive: vec![artifact("positive")],
                negative: vec![missing],
                exemption: None,
            },
            CoverageInput {
                requirement_id: docs_id.to_string(),
                positive: Vec::new(),
                negative: Vec::new(),
                exemption: Some(CoverageExemption {
                    class: "documentation-only".to_string(),
                    evidence: "README.md#Testing".to_string(),
                }),
            },
            CoverageInput {
                requirement_id: "molten.testing.trace.deleted".to_string(),
                positive: vec![artifact("stale-positive")],
                negative: vec![artifact("stale-negative")],
                exemption: None,
            },
        ],
        require_receipt_backed: false,
    };
    assert_manifest_and_gate_parity(&input, "deny");
}

/// The kernel's verification-run receipt is byte-identical to the receipt the shell built with the
/// rail's `IOValue` builders before the extraction.
#[test]
fn verification_run_receipt_bytes_match_the_rail_encoding() {
    let input = VerificationRunInput {
        requirement_id: REQUIREMENT_ID.to_string(),
        coverage_kind: "negative".to_string(),
        target: "negative-target".to_string(),
        argv: vec!["cargo".to_string(), "test".to_string()],
        profile_ref: local_ref("profile"),
        toolchain_refs: vec![local_ref("toolchain")],
        exit_status: -3,
        stdout_ref: local_ref("stdout"),
        stderr_ref: local_ref("stderr"),
        artifact_refs: vec![local_ref("artifact")],
    };
    let receipt = build_verification_run_receipt(&input).expect("receipt");
    let expected = record("verification-run-receipt-v1", vec![
        string("molten.testing.verification-run-receipt.v1"),
        record("decision", vec![string("deny")]),
        record("requirement", vec![string(REQUIREMENT_ID)]),
        record("coverage-kind", vec![string("negative")]),
        record("target", vec![string("negative-target")]),
        record("argv", vec![strings(&input.argv)]),
        record("profile", vec![string(&input.profile_ref)]),
        record("toolchains", vec![strings(&input.toolchain_refs)]),
        record("exit-status", vec![IoValue::new(-3_i64)]),
        record("stdout", vec![string(&input.stdout_ref)]),
        record("stderr", vec![string(&input.stderr_ref)]),
        record("artifacts", vec![strings(&input.artifact_refs)]),
        record("diagnostics", vec![sequence(Vec::new())]),
    ]);
    assert_same_bytes(&receipt.value, &expected);
}
