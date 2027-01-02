//! Non-claim boundary receipts: which guarantees consensus evidence does not establish.

/// Claims consensus evidence denies, with the diagnostic naming why.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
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
) -> crate::roster::denial::Result<super::ConsensusClaimBoundaryReceipt> {
    crate::roster::screening::require_ref(
        &input.group_ref,
        crate::roster::screening::RegistryLabel("consensus claim group ref"),
    )?;
    crate::roster::screening::validate_non_empty(
        &input.claim,
        crate::roster::screening::RegistryLabel("consensus claim"),
    )?;
    crate::roster::screening::validate_refs(&input.evidence_refs, "consensus claim evidence ref")?;
    let diagnostics = claim_boundary_diagnostics(&input.claim);
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    debug_assert_eq!(diagnostics.is_empty(), decision == "pass");
    debug_assert!(!input.claim.is_empty());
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

const CLAIM_BOUNDARY_RECEIPT_SPEC: crate::roster::columns::ReceiptEnvelopeSpec =
    crate::roster::columns::ReceiptEnvelopeSpec {
        label: "consensus-non-claim-receipt-v1",
        arity: super::CONSENSUS_NON_CLAIM_FIELD_COUNT,
        shape_error: "expected <consensus-non-claim-receipt-v1 ...>",
        schema: super::CONSENSUS_NON_CLAIM_RECEIPT_SCHEMA,
        schema_field: "consensus non-claim schema",
        checks_index: 7,
        required_check: "claim-boundary-evaluated",
        check_context: "consensus non-claim receipt",
        diagnostics_index: 5,
    };

pub fn parse_consensus_claim_boundary_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::roster::denial::Result<super::ConsensusClaimBoundaryReceipt> {
    let parsed = crate::roster::columns::parse_receipt_envelope(value, &CLAIM_BOUNDARY_RECEIPT_SPEC, |fields| {
        crate::roster::columns::record_string(&fields[3], "claim")
    })?;
    Ok(super::ConsensusClaimBoundaryReceipt {
        receipt_ref: parsed.receipt_ref,
        decision: parsed.decision,
        claim: parsed.extra,
        diagnostics: parsed.diagnostics,
        value: parsed.value,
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
