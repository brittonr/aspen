// r[verify molten.evidence_gates.no_std_evidence_proof_kernel]

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const WORKFLOW: &str = "release-evidence-fixture";

fn local_ref(label: &str) -> String {
    molten_preserves_core::identity::ContentRef::of_bytes(label.as_bytes()).into_string()
}

fn field(path: &str, value: &str, is_ref: bool) -> EvidenceField {
    EvidenceField {
        path: path.to_owned(),
        value: value.to_owned(),
        is_ref,
    }
}

fn summary(fields: Vec<EvidenceField>) -> EvidenceSummary {
    EvidenceSummary {
        workflow: WORKFLOW.to_owned(),
        fields,
    }
}

fn input(left: Vec<EvidenceField>, right: Vec<EvidenceField>, variances: &[(&str, &str)]) -> ComparisonInput {
    ComparisonInput {
        left: summary(left),
        right: summary(right),
        allowed_variances: variances
            .iter()
            .map(|(path, reason)| AllowedVariance {
                path: (*path).to_owned(),
                reason: (*reason).to_owned(),
            })
            .collect(),
    }
}

fn refusal(input: &ComparisonInput) -> String {
    match assess(input) {
        Err(EvidenceError::Invalid(message)) => message,
        other => panic!("expected an invalid-artifact refusal, got {other:?}"),
    }
}

#[test]
fn equal_refs_pass_and_keep_sorted_left_fields() {
    let bundle = local_ref("bundle");
    let gate = local_ref("gate");
    let left = vec![field("gate", &gate, true), field("bundle", &bundle, true)];
    let assessment = assess(&input(left.clone(), left, &[])).expect("assess");
    assert_eq!(assessment.decision, "pass");
    assert!(assessment.diagnostics.is_empty());
    let paths: Vec<&str> = assessment.normalized_fields.iter().map(|field| field.path.as_str()).collect();
    assert_eq!(paths, ["bundle", "gate"]);
}

#[test]
fn first_unexplained_divergence_denies() {
    let left = vec![
        field("a", &local_ref("a-left"), true),
        field("b", &local_ref("b-left"), true),
    ];
    let right = vec![
        field("a", &local_ref("a-right"), true),
        field("b", &local_ref("b-right"), true),
    ];
    let assessment = assess(&input(left, right, &[])).expect("assess");
    assert_eq!(assessment.decision, "deny");
    assert_eq!(assessment.diagnostics.len(), 1);
    assert_eq!(assessment.diagnostics[0].path, "a");
    assert_eq!(assessment.diagnostics[0].kind, "value-drift");
}

#[test]
fn kind_and_presence_changes_are_reported() {
    let reference = local_ref("same");
    let kind = assess(&input(vec![field("a", &reference, true)], vec![field("a", &reference, false)], &[]))
        .expect("assess kind drift");
    assert_eq!(kind.diagnostics[0].kind, "field-kind-drift");

    let missing = assess(&input(vec![field("a", &reference, true)], vec![field("b", &reference, true)], &[]))
        .expect("assess missing field");
    assert_eq!(missing.diagnostics[0].kind, "missing-right-field");
    assert_eq!(missing.diagnostics[0].right, "<missing>");
}

#[test]
fn declared_volatile_variance_is_normalized() {
    let stable = local_ref("stable");
    let left = vec![field("gate", &stable, true), field("log", "/tmp/left.log", false)];
    let right = vec![field("gate", &stable, true), field("log", "/tmp/right.log", false)];
    assert_eq!(assess(&input(left.clone(), right.clone(), &[])).expect("undeclared").decision, "deny");
    let declared = assess(&input(left, right, &[("log", "diagnostic-log")])).expect("declared");
    assert_eq!(declared.decision, "pass");
}

#[test]
fn invalid_variances_and_summaries_are_refused() {
    let stable = local_ref("stable");
    let fields = vec![field("gate", &stable, true)];
    assert_eq!(
        refusal(&input(fields.clone(), fields.clone(), &[("absent", "runtime-path")])),
        "variance path absent does not name a compared field"
    );
    assert_eq!(
        refusal(&input(fields.clone(), fields.clone(), &[("gate", "ambient-state")])),
        "unsupported drift variance reason ambient-state"
    );
    assert_eq!(refusal(&input(Vec::new(), fields.clone(), &[])), "left drift summary requires fields");
    let bad_ref = refusal(&input(vec![field("gate", "sha256:nope", true)], fields.clone(), &[]));
    assert!(bad_ref.starts_with("invalid drift field ref gate: invalid harness artifact: content ref must start"));

    let mut other_workflow = input(fields.clone(), fields, &[]);
    other_workflow.right.workflow = "other".to_owned();
    assert!(refusal(&other_workflow).starts_with("drift summaries compare different workflows"));
}

#[test]
fn comparison_parts_are_validated_before_encoding() {
    let fields = vec![field("gate", &local_ref("gate"), true)];
    assert!(validate_comparison_parts(WORKFLOW, "pass", &[], &fields).is_ok());
    assert_eq!(
        validate_comparison_parts(WORKFLOW, "maybe", &[], &fields),
        Err(EvidenceError::invalid("unsupported drift decision maybe; expected pass or deny"))
    );
    assert_eq!(
        validate_comparison_parts(" ", "pass", &[], &fields),
        Err(EvidenceError::invalid("drift workflow must not be empty"))
    );
}
