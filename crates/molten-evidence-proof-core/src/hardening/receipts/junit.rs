//! CI test-run receipts: a nextest run bound to its source, config, metadata and JUnit refs.

use crate::denial::*;
use crate::hardening::model::*;
use crate::hardening::vocabulary::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const MINIMUM_CI_TOTAL_FOR_PASS: u64 = 1;

/// The canonical receipt of a CI test run; JUnit is a view only, bound by ref.
// r[impl molten.testing.ci_run_receipt.canonical_receipt]
// r[impl molten.testing.ci_run_receipt.junit_view_only]
// r[impl molten.testing.ci_run_receipt.nix_nextest_binding]
// r[impl molten.testing.ci_run_receipt.deny_on_missing_metadata]
pub fn build_ci_test_run_receipt(input: &CiTestRunInput) -> Result<CiTestRunReceipt> {
    validate_ci_input(input)?;
    let mut diagnostics = input.diagnostics.clone();
    diagnostics.extend(ci_diagnostics(input)?);
    diagnostics.sort();
    diagnostics.dedup();
    let decision = if diagnostics.is_empty() {
        input.decision.as_str()
    } else {
        DECISION_DENY
    };
    let value = crate::hardening::encode::ci_test_run_value(input, decision, &diagnostics)?;
    Ok(CiTestRunReceipt {
        decision: decision.to_owned(),
        diagnostics,
        receipt_ref: molten_preserves_core::build::canonical_hash(&value),
        value,
    })
}

fn validate_ci_input(input: &CiTestRunInput) -> Result<()> {
    validate_ref(&input.source_ref, molten_preserves_core::view::FieldLabel("ci source"))?;
    crate::hardening::profiles::validate_semantic_profile_id(&input.profile_id)?;
    validate_text(molten_preserves_core::view::FieldLabel("ci command surface"), &input.command_surface)?;
    validate_ref(&input.nextest_config_ref, molten_preserves_core::view::FieldLabel("ci nextest config"))?;
    validate_ref(&input.cargo_metadata_ref, molten_preserves_core::view::FieldLabel("ci cargo metadata"))?;
    validate_ref(&input.binaries_metadata_ref, molten_preserves_core::view::FieldLabel("ci binaries metadata"))?;
    validate_ref(&input.junit_ref, molten_preserves_core::view::FieldLabel("ci junit"))?;
    validate_decision(&input.decision)?;
    input.diagnostics.iter().try_for_each(|diagnostic| {
        validate_text(molten_preserves_core::view::FieldLabel("ci diagnostic"), diagnostic)
    })?;
    input
        .caveats
        .iter()
        .try_for_each(|caveat| validate_text(molten_preserves_core::view::FieldLabel("ci caveat"), caveat))
}

fn ci_diagnostics(input: &CiTestRunInput) -> Result<Vec<String>> {
    let counts = &input.counts;
    let observed = counts
        .passed
        .checked_add(counts.failed)
        .and_then(|count| count.checked_add(counts.skipped))
        .ok_or_else(|| KernelError::invalid("ci counts overflow"))?;
    let is_pass = input.decision == DECISION_PASS;
    let found = [
        (observed > counts.total, "mismatched-counts"),
        (is_pass && counts.total < MINIMUM_CI_TOTAL_FOR_PASS, "missing-test-counts"),
        (is_pass && counts.failed > 0, "failed-tests-with-pass-decision"),
        (input.profile_id == "exploratory" && is_pass, "exploratory-pass-is-diagnostic-only"),
    ];
    debug_assert!(observed >= counts.passed);
    debug_assert!(observed >= counts.failed);
    Ok(found
        .iter()
        .filter(|(is_found, _)| *is_found)
        .map(|(_, diagnostic)| (*diagnostic).to_owned())
        .collect())
}
