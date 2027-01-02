//! Tamper matrices, Hegel counterexample fixtures and promotions and CLI receipt-first gates, with
//! CI test-run receipts and replay smoke gates in their own modules.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(super) mod junit;
pub(super) mod rerun;

use super::model::*;
use super::vocabulary::*;
use crate::denial::*;

type Families = alloc::collections::BTreeMap<String, TamperFamilyInput>;

/// Every family exercised with every required mutation, each case denying without pass evidence.
// r[impl molten.testing.tamper_matrix.generated_cases]
// r[impl molten.testing.tamper_matrix.coverage]
// r[impl molten.testing.tamper_matrix.fail_closed]
pub fn build_tamper_matrix(input: &TamperMatrixInput) -> Result<TamperMatrix> {
    validate_ref(&input.subject_ref, molten_preserves_core::view::FieldLabel("tamper subject"))?;
    ensure_bound(input.families.len(), "tamper families")?;
    ensure_bound(input.cases.len(), "tamper cases")?;
    let (families, mut diagnostics) = family_map(&input.families)?;
    diagnostics.reserve(input.cases.len());
    let mut seen = alloc::collections::BTreeSet::new();
    for case in &input.cases {
        diagnostics.extend(validate_tamper_case(case, &families)?);
        let key = format!("{}|{}", case.family, case.mutation);
        if !seen.insert(key.clone()) {
            diagnostics.push(format!("duplicate-tamper-case:{key}"));
        }
    }
    diagnostics.extend(
        families
            .keys()
            .flat_map(|family| REQUIRED_TAMPER_MUTATIONS.iter().map(move |mutation| format!("{family}|{mutation}")))
            .filter(|key| !seen.contains(key))
            .map(|key| format!("missing-tamper-case:{key}")),
    );
    diagnostics.sort();
    diagnostics.dedup();
    let decision = decision_for(&diagnostics);
    let value = super::encode::tamper_matrix_value(input, decision, &diagnostics)?;
    debug_assert_eq!(decision == DECISION_PASS, diagnostics.is_empty());
    debug_assert!(seen.len() <= input.cases.len());
    Ok(TamperMatrix {
        decision: decision.to_owned(),
        diagnostics,
        generated_cases: input.cases.clone(),
        matrix_ref: molten_preserves_core::build::canonical_hash(&value),
        value,
    })
}

/// A replayable, redacted Hegel counterexample fixture.
// r[impl molten.testing.hegel_counterexample.replay_fixture]
// r[impl molten.testing.hegel_counterexample.redaction]
pub fn build_hegel_counterexample_fixture(input: &HegelCounterexampleInput) -> Result<HegelCounterexampleFixture> {
    validate_text(molten_preserves_core::view::FieldLabel("hegel property id"), &input.property_id)?;
    validate_requirement_ids(&input.requirement_ids)?;
    validate_ref(&input.generator_profile_ref, molten_preserves_core::view::FieldLabel("hegel generator profile"))?;
    validate_ref(&input.shrunk_input_ref, molten_preserves_core::view::FieldLabel("hegel shrunk input"))?;
    validate_ref(&input.replay_identity_ref, molten_preserves_core::view::FieldLabel("hegel replay identity"))?;
    validate_ref_list("hegel trace refs", &input.trace_refs)?;
    validate_ref_list("hegel receipt refs", &input.receipt_refs)?;
    validate_text(molten_preserves_core::view::FieldLabel("hegel confidentiality"), &input.confidentiality)?;
    let mut validation_diagnostics = [
        (input.generation_seed.trim().is_empty(), "missing-seed"),
        (input.shrink_path.is_empty(), "missing-shrink-path"),
        (input.diagnostics.is_empty(), "missing-diagnostics"),
        (input.confidentiality == "sensitive", "sensitive-input-not-redacted"),
    ]
    .iter()
    .filter(|(is_missing, _)| *is_missing)
    .map(|(_, diagnostic)| (*diagnostic).to_owned())
    .collect::<Vec<_>>();
    validation_diagnostics.sort();
    let is_valid = validation_diagnostics.is_empty();
    let decision = decision_for(&validation_diagnostics);
    let mut output_diagnostics = validation_diagnostics;
    output_diagnostics.extend(input.diagnostics.iter().cloned());
    output_diagnostics.sort();
    output_diagnostics.dedup();
    let value = super::encode::hegel_fixture_value(input, decision, &output_diagnostics)?;
    debug_assert!(!input.property_id.trim().is_empty());
    debug_assert_eq!(decision == DECISION_PASS, is_valid);
    Ok(HegelCounterexampleFixture {
        decision: decision.to_owned(),
        diagnostics: output_diagnostics,
        fixture_ref: molten_preserves_core::build::canonical_hash(&value),
        value,
    })
}

/// A reviewed promotion of a counterexample fixture into a regression suite.
// r[impl molten.testing.hegel_counterexample.promotion]
pub fn build_hegel_promotion_record(input: &HegelPromotionInput) -> Result<CiTestRunReceipt> {
    validate_ref(&input.source_fixture_ref, molten_preserves_core::view::FieldLabel("hegel source fixture"))?;
    validate_ref(&input.new_suite_entry_ref, molten_preserves_core::view::FieldLabel("hegel new suite entry"))?;
    validate_ref(&input.review_ref, molten_preserves_core::view::FieldLabel("hegel review"))?;
    validate_text(molten_preserves_core::view::FieldLabel("hegel property id"), &input.property_id)?;
    validate_text(molten_preserves_core::view::FieldLabel("hegel reason"), &input.reason)?;
    let mut diagnostics = Vec::new();
    if !matches!(input.status.as_str(), "regression-pass" | "known-deny") {
        diagnostics.push(format!("unsupported-promotion-status:{}", input.status));
    }
    let decision = decision_for(&diagnostics);
    let value = super::encode::hegel_promotion_value(input, decision, &diagnostics)?;
    Ok(CiTestRunReceipt {
        decision: decision.to_owned(),
        diagnostics,
        receipt_ref: molten_preserves_core::build::canonical_hash(&value),
        value,
    })
}

/// An evidence-bearing CLI command names canonical artifacts; a negative case names its failure
/// artifact.
// r[impl molten.testing.cli_receipt_first.normative_artifacts]
// r[impl molten.testing.cli_receipt_first.stdout_diagnostic_only]
// r[impl molten.testing.cli_receipt_first.negative_fail_closed]
pub fn build_cli_receipt_first_gate(input: &CliReceiptFirstInput) -> Result<CliReceiptFirstGate> {
    validate_text(molten_preserves_core::view::FieldLabel("cli command"), &input.command)?;
    ensure_bound(input.canonical_artifact_refs.len(), "cli artifact refs")?;
    ensure_bound(input.rendered_output_kinds.len(), "cli rendered output kinds")?;
    let mut diagnostics = input.diagnostics.clone();
    for reference in &input.canonical_artifact_refs {
        validate_ref(reference, molten_preserves_core::view::FieldLabel("cli canonical artifact"))?;
    }
    for kind in &input.rendered_output_kinds {
        if !matches!(kind.as_str(), "stdout" | "stderr" | "markdown" | "json" | "junit" | "terminal-summary") {
            return Err(KernelError::invalid(format!("unsupported rendered output kind {kind}")));
        }
    }
    if input.evidence_bearing && input.canonical_artifact_refs.is_empty() {
        diagnostics.push("missing-canonical-artifact".to_owned());
    }
    if input.negative_case {
        match input.failure_artifact_ref.as_ref() {
            Some(reference) => {
                validate_ref(reference, molten_preserves_core::view::FieldLabel("cli failure artifact"))?
            }
            None => diagnostics.push("missing-negative-failure-artifact".to_owned()),
        }
    }
    diagnostics.sort();
    diagnostics.dedup();
    let decision = decision_for(&diagnostics);
    let value = super::encode::cli_receipt_first_value(input, decision, &diagnostics)?;
    debug_assert!(!input.command.trim().is_empty());
    debug_assert_eq!(decision == DECISION_PASS, diagnostics.is_empty());
    Ok(CliReceiptFirstGate {
        decision: decision.to_owned(),
        diagnostics,
        gate_ref: molten_preserves_core::build::canonical_hash(&value),
        value,
    })
}

/// The families by name, with a `duplicate-family` diagnostic for each repeated name; every family
/// is validated first, in input order.
fn family_map(families: &[TamperFamilyInput]) -> Result<(Families, Vec<String>)> {
    families.iter().try_for_each(validate_tamper_family)?;
    let mut output = Families::new();
    let duplicates = families
        .iter()
        .filter(|family| output.insert(family.family.clone(), (*family).clone()).is_some())
        .map(|family| format!("duplicate-family:{}", family.family))
        .collect();
    Ok((output, duplicates))
}

fn validate_tamper_family(family: &TamperFamilyInput) -> Result<()> {
    validate_text(molten_preserves_core::view::FieldLabel("tamper family"), &family.family)?;
    validate_ref(&family.control_ref, molten_preserves_core::view::FieldLabel("tamper control"))?;
    validate_text(molten_preserves_core::view::FieldLabel("tamper parser"), &family.parser)?;
    validate_text(molten_preserves_core::view::FieldLabel("tamper gate"), &family.gate)
}

/// The fallible field checks run first, in field order; every other finding is a diagnostic.
fn validate_tamper_case(case: &TamperCaseInput, families: &Families) -> Result<Vec<String>> {
    validate_text(molten_preserves_core::view::FieldLabel("tamper case family"), &case.family)?;
    validate_ref(&case.fixture_ref, molten_preserves_core::view::FieldLabel("tamper fixture"))?;
    validate_text(molten_preserves_core::view::FieldLabel("tamper expected diagnostic"), &case.expected_diagnostic)?;
    validate_decision(&case.decision)?;
    let (family, mutation) = (&case.family, &case.mutation);
    let findings = [
        (!families.contains_key(family)).then(|| format!("unknown-family:{family}")),
        (!REQUIRED_TAMPER_MUTATIONS.contains(&mutation.as_str())).then(|| format!("unsupported-mutation:{mutation}")),
        (case.decision != DECISION_DENY).then(|| format!("tamper-case-not-deny:{family}:{mutation}")),
        case.pass_evidence_ref
            .is_some()
            .then(|| format!("tamper-case-emits-pass-evidence:{family}:{mutation}")),
    ];
    Ok(findings.into_iter().flatten().collect())
}
