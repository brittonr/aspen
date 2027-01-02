//! Commitment replay receipts: replay compares commitments without plaintext, and a replay that
//! needs plaintext must cite a recorded reveal.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vault::grammar::*;
use crate::vault::rules::*;

const MATCH_CHECKS: [&str; 3] = ["commitment-match", "plaintext-not-required", "replay-without-plaintext"];
const PLAINTEXT_CHECKS: [&str; 3] = ["commitment-comparison", "plaintext-required", "diagnostic-only"];
const MISMATCH_CHECKS: [&str; 3] = ["commitment-mismatch", "fail-closed", "audit-receipt"];
const DIAGNOSTICS_LABEL: &str = "commitment replay diagnostics";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitmentReplayInput {
    pub expected_commitment_ref: String,
    pub actual_commitment_ref: String,
    pub reveal_receipt_ref: Option<String>,
    pub is_plaintext_required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitmentReplayReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub expected_commitment_ref: String,
    pub actual_commitment_ref: String,
    pub reveal_receipt_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// The check names of the path that produced a receipt; the decision carries the outcome.
fn replay_checks(decision: &str, is_plaintext_required: bool) -> [&'static str; 3] {
    if decision == "pass" {
        MATCH_CHECKS
    } else if is_plaintext_required {
        PLAINTEXT_CHECKS
    } else {
        MISMATCH_CHECKS
    }
}

fn replay_diagnostics(input: &CommitmentReplayInput) -> Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    if input.expected_commitment_ref != input.actual_commitment_ref {
        diagnostics.push("secret commitment mismatch during replay".to_string());
    }
    if input.is_plaintext_required && input.reveal_receipt_ref.is_none() {
        diagnostics.push("plaintext-required replay needs recorded effect response or reveal receipt".to_string());
    }
    bounded_diagnostics(diagnostics, DIAGNOSTICS_LABEL)
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn commitment_replay_receipt_value(input: &CommitmentReplayInput) -> Result<PackedValue> {
    validate_ref(&input.expected_commitment_ref, molten_preserves_core::view::FieldLabel("expected commitment"))?;
    validate_ref(&input.actual_commitment_ref, molten_preserves_core::view::FieldLabel("actual commitment"))?;
    validate_optional_ref(input.reveal_receipt_ref.as_deref(), "commitment replay reveal receipt")?;
    let diagnostics = replay_diagnostics(input)?;
    let decision = decision_of(&diagnostics);
    let checks = replay_checks(decision, input.is_plaintext_required);
    Ok(record("commitment-replay-receipt-v1", vec![
        string(SECRET_COMMITMENT_REPLAY_RECEIPT_SCHEMA),
        record("decision", vec![string(decision)]),
        record("expected", vec![string(&input.expected_commitment_ref)]),
        record("actual", vec![string(&input.actual_commitment_ref)]),
        record("reveal-receipt", vec![optional_ref_value(input.reveal_receipt_ref.as_deref())]),
        record("plaintext-required", vec![bool_value(BooleanAtom::from(input.is_plaintext_required))]),
        diagnostics_value(&diagnostics),
        checks_value(&checks.map(|name| (name, "pass"))),
    ]))
}

pub fn parse_commitment_replay_receipt(value: &PackedValue) -> Result<CommitmentReplayReceipt> {
    let fields = fields_of(value, "commitment-replay-receipt-v1", 8)?;
    require_schema(
        &fields[0],
        SECRET_COMMITMENT_REPLAY_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("commitment replay"),
    )?;
    let decision = read_decision(&fields[1])?;
    let expected_commitment_ref =
        read_ref(&fields[2], "expected", molten_preserves_core::view::FieldLabel("expected commitment"))?;
    let actual_commitment_ref =
        read_ref(&fields[3], "actual", molten_preserves_core::view::FieldLabel("actual commitment"))?;
    let reveal_receipt_ref = read_optional_ref(
        &fields[4],
        "reveal-receipt",
        molten_preserves_core::view::FieldLabel("commitment replay reveal"),
    )?;
    let is_plaintext_required =
        read_bool(&fields[5], "plaintext-required", molten_preserves_core::view::FieldLabel("plaintext required"))?;
    let diagnostics = read_diagnostics(&fields[6])?;
    require_checks(&fields[7], &replay_checks(&decision, is_plaintext_required))?;
    debug_assert_eq!(fields.len(), 8);
    debug_assert!(!decision.is_empty());
    Ok(CommitmentReplayReceipt {
        receipt_ref: canonical_hash(value),
        decision,
        expected_commitment_ref,
        actual_commitment_ref,
        reveal_receipt_ref,
        diagnostics,
        value: value.clone(),
    })
}
