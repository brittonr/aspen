use super::*;

pub(super) const REQUIREMENT_ID: &str = "molten.testing.trace.fixture";
pub(super) const NEGATIVE_ID: &str = "molten.testing.trace.negative";
pub(super) const PROPERTY_CASES: u64 = 16;
pub(super) const PROPERTY_SALT_MAX: u64 = 1_000_000;

pub(super) fn local_ref(label: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(label.as_bytes())
}

pub(super) struct RequirementSpec<'a> {
    pub(super) id: &'a str,
    pub(super) kind: &'a str,
    pub(super) changed: bool,
}

pub(super) fn requirement(spec: RequirementSpec<'_>) -> RequirementInput {
    RequirementInput {
        id: spec.id.to_string(),
        source: format!("cairn/specs/testing-harness/spec.md#{}", spec.id),
        kind: spec.kind.to_string(),
        changed: spec.changed,
    }
}

pub(super) fn artifact(label: &str) -> VerificationArtifact {
    compatibility_artifact(CompatibilityArtifactInput {
        target: format!("tests/{label}.rs"),
        command: format!("cargo test {label}"),
        artifact_ref: local_ref(label),
        target_presence: TargetPresence::Present,
    })
}

pub(super) struct ReceiptInputSpec<'a> {
    pub(super) requirement_id: &'a str,
    pub(super) coverage_kind: &'a str,
    pub(super) label: &'a str,
    pub(super) exit_status: i64,
}

pub(super) fn receipt_input(spec: ReceiptInputSpec<'_>) -> VerificationRunInput {
    let label = spec.label;
    VerificationRunInput {
        requirement_id: spec.requirement_id.to_string(),
        coverage_kind: spec.coverage_kind.to_string(),
        target: format!("tests/{label}.rs"),
        argv: vec!["cargo".to_string(), "test".to_string(), label.to_string()],
        profile_ref: local_ref("profile"),
        toolchain_refs: vec![local_ref("toolchain")],
        exit_status: spec.exit_status,
        stdout_ref: local_ref(&format!("{label}-stdout")),
        stderr_ref: local_ref(&format!("{label}-stderr")),
        artifact_refs: vec![local_ref(&format!("{label}-artifact"))],
    }
}

pub(super) struct ProofObligationSpec<'a> {
    pub(super) id: &'a str,
    pub(super) class: &'a str,
    pub(super) subject_ref: &'a str,
    pub(super) decision: &'a str,
}

pub(super) fn proof_obligation(spec: ProofObligationSpec<'_>) -> ObligationInput {
    let id = spec.id;
    ObligationInput {
        id: id.to_string(),
        class: spec.class.to_string(),
        subject_ref: spec.subject_ref.to_string(),
        prerequisite_refs: vec![local_ref(&format!("{id}-pre"))],
        receipt_refs: vec![local_ref(&format!("{id}-receipt"))],
        decision: spec.decision.to_string(),
        requirement_ids: vec![REQUIREMENT_ID.to_string()],
        coverage_kind: Some(
            if spec.decision == "pass" {
                "positive"
            } else {
                "negative"
            }
            .to_string(),
        ),
        caveats: vec!["evidence-only".to_string()],
    }
}

pub(super) struct ProofLayerSpec<'a> {
    pub(super) id: &'a str,
    pub(super) role: &'a str,
    pub(super) subject_ref: &'a str,
    pub(super) child_ids: Vec<String>,
}

pub(super) fn proof_layer(spec: ProofLayerSpec<'_>) -> LayerInput {
    let id = spec.id;
    LayerInput {
        id: id.to_string(),
        role: spec.role.to_string(),
        subject_ref: spec.subject_ref.to_string(),
        decision: if spec.role == "operator-readback" {
            "deny"
        } else {
            "pass"
        }
        .to_string(),
        child_ids: spec.child_ids,
        evidence_refs: vec![local_ref(&format!("{id}-evidence"))],
        caveats: vec!["evidence-only".to_string()],
    }
}

pub(super) fn deny_case(class: &str) -> DenyPathCaseInput {
    let state_ref = local_ref("same-state");
    DenyPathCaseInput {
        class: class.to_string(),
        fixture_ref: local_ref(&format!("{class}-fixture")),
        expected_decision: "deny".to_string(),
        before_state_ref: Some(state_ref.clone()),
        after_state_ref: Some(state_ref),
        no_mutation_ref: Some(local_ref(&format!("{class}-no-mutation"))),
    }
}

#[test]
fn complete_positive_and_negative_coverage_passes() {
    let manifest = build_traceability_manifest(&TraceabilityInput {
        requirements: vec![requirement(RequirementSpec {
            id: REQUIREMENT_ID,
            kind: "evidence",
            changed: true,
        })],
        coverage: vec![CoverageInput {
            requirement_id: REQUIREMENT_ID.to_string(),
            positive: vec![artifact("positive")],
            negative: vec![artifact("negative")],
            exemption: None,
        }],
        require_receipt_backed: false,
    })
    .expect("traceability manifest");
    assert_eq!(manifest.decision, "pass");
    assert_eq!(manifest.summary.covered, vec![REQUIREMENT_ID.to_string()]);
    assert_eq!(manifest.summary.compatibility_only, vec![REQUIREMENT_ID.to_string()]);
    let gate = traceability_gate_value(&manifest).expect("traceability gate");
    assert!(
        molten_preserves_shell::to_text(&gate)
            .expect("render gate")
            .contains("requirement-traceability-gate-v1")
    );
}

#[test]
fn missing_negative_coverage_denies_changed_requirement() {
    let manifest = build_traceability_manifest(&TraceabilityInput {
        requirements: vec![requirement(RequirementSpec {
            id: NEGATIVE_ID,
            kind: "evidence",
            changed: true,
        })],
        coverage: vec![CoverageInput {
            requirement_id: NEGATIVE_ID.to_string(),
            positive: vec![artifact("positive-only")],
            negative: Vec::new(),
            exemption: None,
        }],
        require_receipt_backed: false,
    })
    .expect("traceability manifest");
    assert_eq!(manifest.decision, "deny");
    assert_eq!(manifest.summary.missing_negative, vec![NEGATIVE_ID.to_string()]);
}

#[test]
fn stale_requirement_id_is_reported() {
    let manifest = build_traceability_manifest(&TraceabilityInput {
        requirements: vec![requirement(RequirementSpec {
            id: REQUIREMENT_ID,
            kind: "evidence",
            changed: true,
        })],
        coverage: vec![CoverageInput {
            requirement_id: "molten.testing.trace.deleted".to_string(),
            positive: vec![artifact("stale-positive")],
            negative: vec![artifact("stale-negative")],
            exemption: None,
        }],
        require_receipt_backed: false,
    })
    .expect("traceability manifest");
    assert_eq!(manifest.decision, "deny");
    assert!(manifest.summary.stale_reference.iter().any(|id| id == "molten.testing.trace.deleted"));
}

#[test]
fn missing_artifact_ref_is_stale() {
    let mut bad = artifact("missing-artifact");
    bad.artifact_present = false;
    let manifest = build_traceability_manifest(&TraceabilityInput {
        requirements: vec![requirement(RequirementSpec {
            id: REQUIREMENT_ID,
            kind: "evidence",
            changed: true,
        })],
        coverage: vec![CoverageInput {
            requirement_id: REQUIREMENT_ID.to_string(),
            positive: vec![artifact("positive")],
            negative: vec![bad],
            exemption: None,
        }],
        require_receipt_backed: false,
    })
    .expect("traceability manifest");
    assert_eq!(manifest.decision, "deny");
    assert_eq!(manifest.summary.stale_reference, vec![REQUIREMENT_ID.to_string()]);
}

#[test]
fn documentation_requirement_can_be_exempted() {
    let manifest = build_traceability_manifest(&TraceabilityInput {
        requirements: vec![requirement(RequirementSpec {
            id: REQUIREMENT_ID,
            kind: "documentation",
            changed: true,
        })],
        coverage: vec![CoverageInput {
            requirement_id: REQUIREMENT_ID.to_string(),
            positive: Vec::new(),
            negative: Vec::new(),
            exemption: Some(CoverageExemption {
                class: "documentation-only".to_string(),
                evidence: "README.md#Testing".to_string(),
            }),
        }],
        require_receipt_backed: false,
    })
    .expect("traceability manifest");
    assert_eq!(manifest.decision, "pass");
    assert_eq!(manifest.summary.exempt, vec![REQUIREMENT_ID.to_string()]);
}

#[test]
fn requirement_ids_are_extracted_from_markdown_sources() {
    let requirements = requirements_from_sources(&[SpecSource {
        source: "cairn/specs/testing-harness/spec.md".to_string(),
        markdown: "r[molten.testing.trace.fixture] text\nr[molten.testing.trace.negative] text".to_string(),
        changed: false,
        default_kind: "evidence".to_string(),
    }])
    .expect("extract requirements");
    assert_eq!(requirements.len(), [REQUIREMENT_ID, NEGATIVE_ID].len());
    assert!(requirements.iter().any(|requirement| requirement.id == REQUIREMENT_ID));
    assert!(requirements.iter().any(|requirement| requirement.id == NEGATIVE_ID));
}
