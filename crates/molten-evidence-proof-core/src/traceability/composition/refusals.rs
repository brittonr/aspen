//! Deny-path matrices: every required deny class covered once, denying, and a denied mutation
//! proven absent.

use super::super::checks::*;
use super::super::encode::*;
use super::proofs::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const DENY_DIAGNOSTICS: &str = "deny path diagnostics";

pub fn build_deny_path_matrix(input: &DenyPathMatrixInput) -> Result<DenyPathMatrix> {
    validate_text(molten_preserves_core::view::FieldLabel("deny path gate"), &input.gate)?;
    crate::refs::validate_labeled_ref(
        &input.subject_ref,
        molten_preserves_core::view::FieldLabel("deny path subject"),
    )?;
    ensure_count_at_most(CountLimit {
        count: input.cases.len(),
        maximum: MAX_COVERAGE_ITEMS,
        label: "deny path cases",
    })?;
    let mut diagnostics = deny_path_diagnostics(input)?;
    diagnostics.sort();
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let value = deny_path_matrix_value(input, decision, &diagnostics)?;
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    debug_assert!(input.cases.len() <= MAX_COVERAGE_ITEMS);
    Ok(DenyPathMatrix {
        decision: decision.to_owned(),
        gate: input.gate.clone(),
        subject_ref: input.subject_ref.clone(),
        diagnostics,
        matrix_ref: molten_preserves_core::build::canonical_hash(&value),
        value,
    })
}

fn deny_path_diagnostics(input: &DenyPathMatrixInput) -> Result<Vec<String>> {
    let case_diagnostics = checked_mul_count(CountOperands {
        left: input.cases.len(),
        right: MAX_DENY_DIRECT_DIAGNOSTICS_PER_CASE,
        label: DENY_DIAGNOSTICS,
    })?;
    let max_diagnostics = checked_add_count(CountOperands {
        left: case_diagnostics,
        right: REQUIRED_DENY_CLASSES.len(),
        label: DENY_DIAGNOSTICS,
    })?;
    let mut diagnostics = Vec::with_capacity(input.cases.len());
    let mut sink = Sink::new(&mut diagnostics, max_diagnostics, DENY_DIAGNOSTICS);
    let mut classes = alloc::collections::BTreeSet::new();
    for case in &input.cases {
        validate_deny_path_case(case)?;
        if !classes.insert(case.class.clone()) {
            sink.push(format!("duplicate-deny-class:{}", case.class))?;
        }
        if case.expected_decision != "deny" {
            sink.push(format!("wrong-deny-decision:{}", case.class))?;
        }
        if case.class == "denied-mutation" && !has_mutation_absence_artifact(case) {
            sink.push("missing-no-mutation-evidence:denied-mutation")?;
        }
    }
    for required in REQUIRED_DENY_CLASSES {
        if !classes.contains(*required) {
            sink.push(format!("missing-deny-class:{required}"))?;
        }
    }
    debug_assert!(diagnostics.len() <= max_diagnostics);
    debug_assert!(classes.len() <= input.cases.len());
    Ok(diagnostics)
}

fn validate_deny_path_case(case: &DenyPathCaseInput) -> Result<()> {
    validate_deny_class(&case.class)?;
    crate::refs::validate_labeled_ref(&case.fixture_ref, molten_preserves_core::view::FieldLabel("deny fixture"))?;
    validate_decision(&case.expected_decision)?;
    let states = [
        (&case.before_state_ref, "deny before state"),
        (&case.after_state_ref, "deny after state"),
        (&case.no_mutation_ref, "deny no-mutation receipt"),
    ];
    for (reference, label) in states {
        if let Some(reference) = reference {
            crate::refs::validate_labeled_ref(reference, molten_preserves_core::view::FieldLabel(label))?;
        }
    }
    Ok(())
}

fn has_mutation_absence_artifact(case: &DenyPathCaseInput) -> bool {
    case.no_mutation_ref.is_some()
        || matches!((&case.before_state_ref, &case.after_state_ref), (Some(before), Some(after)) if before == after)
}

fn deny_path_matrix_value(
    input: &DenyPathMatrixInput,
    decision: &str,
    diagnostics: &[String],
) -> Result<molten_preserves_core::model::PackedValue> {
    let cases = input.cases.iter().map(case_value).collect();
    Ok(molten_preserves_core::build::record("proof-deny-path-matrix-v1", vec![
        molten_preserves_core::build::string(DENY_PATH_MATRIX_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(decision)]),
        molten_preserves_core::build::record("gate", vec![molten_preserves_core::build::string(&input.gate)]),
        molten_preserves_core::build::record("subject", vec![molten_preserves_core::build::string(&input.subject_ref)]),
        molten_preserves_core::build::record("cases", vec![molten_preserves_core::build::sequence(cases)]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::sequence(
            string_values(diagnostics)?,
        )]),
        molten_preserves_core::build::record("caveats", vec![molten_preserves_core::build::sequence(vec![
            molten_preserves_core::build::string("deny-path evidence proves only the declared gate scope"),
            molten_preserves_core::build::string("logs are diagnostic-only"),
        ])]),
    ]))
}

fn case_value(case: &DenyPathCaseInput) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("case", vec![
        molten_preserves_core::build::record("class", vec![molten_preserves_core::build::string(&case.class)]),
        molten_preserves_core::build::record("fixture", vec![molten_preserves_core::build::string(&case.fixture_ref)]),
        molten_preserves_core::build::record("expected-decision", vec![molten_preserves_core::build::string(
            &case.expected_decision,
        )]),
        molten_preserves_core::build::record("before-state", vec![molten_preserves_core::build::optional_ref_value(
            case.before_state_ref.as_deref(),
        )]),
        molten_preserves_core::build::record("after-state", vec![molten_preserves_core::build::optional_ref_value(
            case.after_state_ref.as_deref(),
        )]),
        molten_preserves_core::build::record("no-mutation", vec![molten_preserves_core::build::optional_ref_value(
            case.no_mutation_ref.as_deref(),
        )]),
    ])
}
