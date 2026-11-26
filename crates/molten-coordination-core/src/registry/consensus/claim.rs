//! Non-claim boundary receipts: which guarantees consensus evidence does not establish.

use crate::registry::error::Result;
use crate::registry::fields::parse_checks;
use crate::registry::fields::parse_string_sequence;
use crate::registry::fields::record_fields_or;
use crate::registry::fields::record_string;
use crate::registry::fields::require_check;
use crate::registry::fields::require_schema;
use crate::registry::validate::require_ref;
use crate::registry::validate::validate_non_empty;
use crate::registry::validate::validate_refs;

/// Claims consensus evidence denies, with the diagnostic naming why.
const DENIED_CLAIMS: &[(&str, &str)] = &[
    ("byzantine-tolerance", "consensus evidence does not claim Byzantine tolerance"),
    ("general-purpose-database", "consensus evidence is not a general database guarantee"),
    ("ordinary-actor-ordering", "consensus evidence does not order ordinary actor traffic"),
    ("global-dataspace-consistency", "consensus evidence does not prove global dataspace consistency"),
    ("transport-delivery-correctness", "consensus evidence does not prove transport delivery correctness"),
    (
        "lease-read-without-timing-policy",
        "lease reads require accepted timing assumptions and policy evidence",
    ),
    (
        "production-leaderless-without-evidence",
        "leaderless production profile requires accepted proof policy simulation placement and membership evidence",
    ),
];
const SUPPORTED_CLAIM: &str = "control-plane-consensus";

// r[impl molten.consensus.non_claim_boundaries]
pub fn consensus_claim_boundary_receipt(
    input: &super::ConsensusClaimBoundaryInput,
) -> Result<super::ConsensusClaimBoundaryReceipt> {
    require_ref(&input.group_ref, "consensus claim group ref")?;
    validate_non_empty(&input.claim, "consensus claim")?;
    validate_refs(&input.evidence_refs, "consensus claim evidence ref")?;
    let diagnostics = claim_boundary_diagnostics(&input.claim);
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let value = molten_preserves_core::build::record("consensus-non-claim-receipt-v1", vec![
        molten_preserves_core::build::string(super::CONSENSUS_NON_CLAIM_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(decision)]),
        molten_preserves_core::build::record("group", vec![molten_preserves_core::build::string(&input.group_ref)]),
        molten_preserves_core::build::record("claim", vec![molten_preserves_core::build::string(&input.claim)]),
        molten_preserves_core::build::record("evidence", vec![molten_preserves_core::build::refs_sequence(
            &input.evidence_refs,
        )]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::refs_sequence(
            &diagnostics,
        )]),
        molten_preserves_core::build::record("boundary", vec![molten_preserves_core::build::string(
            "consensus-evidence-non-claim",
        )]),
        molten_preserves_core::build::checks_value(&[
            ("claim-boundary-evaluated", "pass"),
            ("unsupported-claim-denied", decision),
        ]),
    ]);
    Ok(super::ConsensusClaimBoundaryReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(&value),
        decision: decision.to_owned(),
        claim: input.claim.clone(),
        diagnostics,
        value,
    })
}

pub fn parse_consensus_claim_boundary_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<super::ConsensusClaimBoundaryReceipt> {
    let fields = record_fields_or(
        value,
        "consensus-non-claim-receipt-v1",
        super::CONSENSUS_NON_CLAIM_FIELD_COUNT,
        "expected <consensus-non-claim-receipt-v1 ...>",
    )?;
    require_schema(&fields[0], super::CONSENSUS_NON_CLAIM_RECEIPT_SCHEMA, "consensus non-claim schema")?;
    require_check(&parse_checks(&fields[7])?, "claim-boundary-evaluated", "consensus non-claim receipt")?;
    Ok(super::ConsensusClaimBoundaryReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(value),
        decision: record_string(&fields[1], "decision")?,
        claim: record_string(&fields[3], "claim")?,
        diagnostics: parse_string_sequence(&fields[5], "diagnostics")?,
        value: value.clone(),
    })
}

fn claim_boundary_diagnostics(claim: &str) -> Vec<String> {
    if claim == SUPPORTED_CLAIM {
        return Vec::new();
    }
    let diagnostic = DENIED_CLAIMS
        .iter()
        .find(|(denied, _)| *denied == claim)
        .map_or_else(|| format!("unsupported consensus claim {claim}"), |(_, text)| (*text).to_owned());
    vec![diagnostic]
}
