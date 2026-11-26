//! Engine conformance receipts: required cases, canonical replay state, and normalized receipts.

use crate::registry::MAX_RAFT_DIAGNOSTICS;
use crate::registry::error::Result;
use crate::registry::fields::parse_checks;
use crate::registry::fields::parse_string_sequence;
use crate::registry::fields::record_fields_or;
use crate::registry::fields::record_string;
use crate::registry::fields::require_check;
use crate::registry::fields::require_schema;
use crate::registry::validate::ensure_count_at_most;
use crate::registry::validate::require_ref;
use crate::registry::validate::validate_algorithm_name;
use crate::registry::validate::validate_non_empty;
use crate::registry::validate::validate_refs;
use crate::registry::validate::validate_string_items;

// r[impl molten.testing.consensus_engine_conformance]
pub fn consensus_engine_conformance_receipt(
    input: &super::types::ConsensusEngineConformanceInput,
) -> Result<super::types::ConsensusEngineConformanceReceipt> {
    validate_conformance_input(input)?;
    let diagnostics = conformance_diagnostics(input);
    ensure_count_at_most(diagnostics.len(), MAX_RAFT_DIAGNOSTICS, "consensus conformance diagnostics")?;
    let decision = super::pass_or_deny(diagnostics.is_empty());
    let value = consensus_engine_conformance_receipt_value(input, decision, &diagnostics);
    Ok(super::types::ConsensusEngineConformanceReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(&value),
        decision: decision.to_owned(),
        fixture_id: input.fixture_id.clone(),
        diagnostics,
        value,
    })
}

fn validate_conformance_input(input: &super::types::ConsensusEngineConformanceInput) -> Result<()> {
    validate_algorithm_name(&input.algorithm_profile)?;
    validate_non_empty(&input.profile_version, "consensus conformance profile version")?;
    validate_non_empty(&input.fixture_id, "consensus conformance fixture id")?;
    validate_string_items(&input.passed_cases, "consensus conformance case")?;
    require_ref(&input.expected_state_ref, "consensus conformance expected state ref")?;
    require_ref(&input.actual_state_ref, "consensus conformance actual state ref")?;
    validate_refs(&input.normalized_receipt_refs, "consensus conformance normalized receipt ref")
}

fn conformance_diagnostics(input: &super::types::ConsensusEngineConformanceInput) -> Vec<String> {
    let mut diagnostics = required_conformance_cases()
        .iter()
        .filter(|required| !input.passed_cases.iter().any(|value| value == *required))
        .map(|required| format!("missing consensus engine conformance case {required}"))
        .collect::<Vec<_>>();
    if input.expected_state_ref != input.actual_state_ref {
        diagnostics.push(format!(
            "consensus engine replay state mismatch expected {} actual {}",
            input.expected_state_ref, input.actual_state_ref
        ));
    }
    if input.normalized_receipt_refs.is_empty() {
        diagnostics.push("consensus engine conformance requires normalized receipt refs".to_owned());
    }
    diagnostics
}

/// Every case a conformance receipt must report as passed.
pub fn required_conformance_cases() -> &'static [&'static str] {
    &[
        super::CONFORMANCE_CASE_PROPOSAL,
        super::CONFORMANCE_CASE_DUPLICATE_DENIAL,
        super::CONFORMANCE_CASE_LINEARIZABLE_READ,
        super::CONFORMANCE_CASE_LOCAL_STALE_READ,
        super::CONFORMANCE_CASE_SNAPSHOT_RECOVERY,
        super::CONFORMANCE_CASE_MEMBERSHIP_DENIAL,
        super::CONFORMANCE_CASE_CANONICAL_REPLAY,
        super::CONFORMANCE_CASE_NORMALIZED_RECEIPT,
    ]
}

fn consensus_engine_conformance_receipt_value(
    input: &super::types::ConsensusEngineConformanceInput,
    decision: &str,
    diagnostics: &[String],
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("consensus-engine-conformance-receipt-v1", vec![
        molten_preserves_core::build::string(super::CONSENSUS_ENGINE_CONFORMANCE_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(decision)]),
        molten_preserves_core::build::record("profile", vec![molten_preserves_core::build::string(
            &input.algorithm_profile,
        )]),
        molten_preserves_core::build::record("version", vec![molten_preserves_core::build::string(
            &input.profile_version,
        )]),
        molten_preserves_core::build::record("fixture", vec![molten_preserves_core::build::string(&input.fixture_id)]),
        molten_preserves_core::build::record("cases", vec![molten_preserves_core::build::refs_sequence(
            &input.passed_cases,
        )]),
        molten_preserves_core::build::record("expected-state", vec![molten_preserves_core::build::string(
            &input.expected_state_ref,
        )]),
        molten_preserves_core::build::record("actual-state", vec![molten_preserves_core::build::string(
            &input.actual_state_ref,
        )]),
        molten_preserves_core::build::record("normalized", vec![molten_preserves_core::build::refs_sequence(
            &input.normalized_receipt_refs,
        )]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::refs_sequence(
            diagnostics,
        )]),
        molten_preserves_core::build::checks_value(&[
            ("deterministic-engine-conformance", decision),
            ("canonical-replay-state", super::pass_or_deny(input.expected_state_ref == input.actual_state_ref)),
            ("normalized-receipt-shape", super::pass_or_deny(!input.normalized_receipt_refs.is_empty())),
        ]),
    ])
}

pub fn parse_consensus_engine_conformance_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<super::types::ConsensusEngineConformanceReceipt> {
    let fields = record_fields_or(
        value,
        "consensus-engine-conformance-receipt-v1",
        super::CONSENSUS_ENGINE_CONFORMANCE_FIELD_COUNT,
        "expected <consensus-engine-conformance-receipt-v1 ...>",
    )?;
    require_schema(&fields[0], super::CONSENSUS_ENGINE_CONFORMANCE_RECEIPT_SCHEMA, "consensus conformance schema")?;
    require_check(&parse_checks(&fields[10])?, "deterministic-engine-conformance", "consensus conformance receipt")?;
    Ok(super::types::ConsensusEngineConformanceReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(value),
        decision: record_string(&fields[1], "decision")?,
        fixture_id: record_string(&fields[4], "fixture")?,
        diagnostics: parse_string_sequence(&fields[9], "diagnostics")?,
        value: value.clone(),
    })
}
