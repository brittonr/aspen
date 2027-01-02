//! Engine conformance receipts: required cases, canonical replay state, and normalized receipts.

// r[impl molten.testing.consensus_engine_conformance]
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub fn consensus_engine_conformance_receipt(
    input: &super::types::ConsensusEngineConformanceInput,
) -> crate::roster::denial::Result<super::types::ConsensusEngineConformanceReceipt> {
    validate_conformance_input(input)?;
    let diagnostics = conformance_diagnostics(input);
    crate::roster::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: diagnostics.len(),
            maximum: crate::roster::MAX_RAFT_DIAGNOSTICS,
        },
        "consensus conformance diagnostics",
    )?;
    let decision = super::pass_or_deny(diagnostics.is_empty());
    let value = consensus_engine_conformance_receipt_value(input, decision, &diagnostics);
    debug_assert_eq!(diagnostics.is_empty(), decision == super::ENGINE_DECISION_PASS);
    debug_assert!(diagnostics.len() <= crate::roster::MAX_RAFT_DIAGNOSTICS);
    Ok(super::types::ConsensusEngineConformanceReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(&value),
        decision: decision.to_owned(),
        fixture_id: input.fixture_id.clone(),
        diagnostics,
        value,
    })
}

fn validate_conformance_input(
    input: &super::types::ConsensusEngineConformanceInput,
) -> crate::roster::denial::Result<()> {
    crate::roster::screening::validate_algorithm_name(&input.algorithm_profile)?;
    crate::roster::screening::validate_non_empty(
        &input.profile_version,
        crate::roster::screening::RegistryLabel("consensus conformance profile version"),
    )?;
    crate::roster::screening::validate_non_empty(
        &input.fixture_id,
        crate::roster::screening::RegistryLabel("consensus conformance fixture id"),
    )?;
    crate::roster::screening::validate_string_items(&input.passed_cases, "consensus conformance case")?;
    crate::roster::screening::require_ref(
        &input.expected_state_ref,
        crate::roster::screening::RegistryLabel("consensus conformance expected state ref"),
    )?;
    crate::roster::screening::require_ref(
        &input.actual_state_ref,
        crate::roster::screening::RegistryLabel("consensus conformance actual state ref"),
    )?;
    crate::roster::screening::validate_refs(
        &input.normalized_receipt_refs,
        "consensus conformance normalized receipt ref",
    )?;
    debug_assert!(!input.fixture_id.is_empty());
    debug_assert!(!input.profile_version.is_empty());
    Ok(())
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

const ENGINE_CONFORMANCE_RECEIPT_SPEC: crate::roster::columns::ReceiptEnvelopeSpec =
    crate::roster::columns::ReceiptEnvelopeSpec {
        label: "consensus-engine-conformance-receipt-v1",
        arity: super::CONSENSUS_ENGINE_CONFORMANCE_FIELD_COUNT,
        shape_error: "expected <consensus-engine-conformance-receipt-v1 ...>",
        schema: super::CONSENSUS_ENGINE_CONFORMANCE_RECEIPT_SCHEMA,
        schema_field: "consensus conformance schema",
        checks_index: 10,
        required_check: "deterministic-engine-conformance",
        check_context: "consensus conformance receipt",
        diagnostics_index: 9,
    };

pub fn parse_consensus_engine_conformance_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::roster::denial::Result<super::types::ConsensusEngineConformanceReceipt> {
    let parsed = crate::roster::columns::parse_receipt_envelope(value, &ENGINE_CONFORMANCE_RECEIPT_SPEC, |fields| {
        crate::roster::columns::record_string(&fields[4], "fixture")
    })?;
    Ok(super::types::ConsensusEngineConformanceReceipt {
        receipt_ref: parsed.receipt_ref,
        decision: parsed.decision,
        fixture_id: parsed.extra,
        diagnostics: parsed.diagnostics,
        value: parsed.value,
    })
}
