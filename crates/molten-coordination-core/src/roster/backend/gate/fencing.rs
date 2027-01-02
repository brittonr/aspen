//! Engine-epoch fencing: only the active engine at its active epoch, or a target epoch activated by
//! a committed switchover receipt, may act.

// r[impl molten.consensus.engine_switchover_fencing]
// r[impl molten.coordination.no_std_coordination_and_registry_kernel]
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub fn consensus_engine_epoch_gate(
    input: &super::types::ConsensusEngineEpochGateInput,
) -> crate::roster::denial::Result<super::types::ConsensusEngineEpochGateReceipt> {
    validate_epoch_gate_input(input)?;
    let diagnostics = epoch_gate_diagnostics(input);
    crate::roster::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: diagnostics.len(),
            maximum: crate::roster::MAX_RAFT_DIAGNOSTICS,
        },
        "consensus engine epoch diagnostics",
    )?;
    let decision = super::pass_or_deny(diagnostics.is_empty());
    let value = consensus_engine_epoch_gate_value(input, decision, &diagnostics);
    Ok(super::types::ConsensusEngineEpochGateReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(&value),
        decision: decision.to_owned(),
        diagnostics,
        value,
    })
}

fn validate_epoch_gate_input(input: &super::types::ConsensusEngineEpochGateInput) -> crate::roster::denial::Result<()> {
    crate::roster::screening::validate_non_empty(
        &input.operation,
        crate::roster::screening::RegistryLabel("consensus engine epoch gate operation"),
    )?;
    crate::roster::screening::validate_algorithm_name(&input.active_profile)?;
    crate::roster::screening::validate_algorithm_name(&input.presented_profile)?;
    crate::roster::screening::require_optional_ref(
        input.activation_receipt_ref.as_deref(),
        "engine activation receipt ref",
    )
}

fn epoch_gate_diagnostics(input: &super::types::ConsensusEngineEpochGateInput) -> Vec<String> {
    let mut diagnostics = Vec::new();
    if input.presented_profile != input.active_profile {
        diagnostics.push(format!(
            "inactive consensus engine profile {}; active profile {}",
            input.presented_profile, input.active_profile
        ));
    }
    if input.presented_engine_epoch < input.active_engine_epoch {
        diagnostics.push(format!(
            "stale engine epoch {}; active epoch {}",
            input.presented_engine_epoch, input.active_engine_epoch
        ));
    }
    if input.presented_engine_epoch > input.active_engine_epoch && input.activation_receipt_ref.is_none() {
        diagnostics.push(format!(
            "target engine epoch {} is not activated by a committed switchover receipt",
            input.presented_engine_epoch
        ));
    }
    debug_assert!(diagnostics.len() <= 3);
    debug_assert!(diagnostics.iter().all(|item| !item.is_empty()));
    diagnostics
}

fn consensus_engine_epoch_gate_value(
    input: &super::types::ConsensusEngineEpochGateInput,
    decision: &str,
    diagnostics: &[String],
) -> molten_preserves_core::model::PackedValue {
    let is_stale = diagnostics.iter().any(|value| value.contains("stale engine epoch"));
    let is_inactive = diagnostics.iter().any(|value| value.contains("not activated"));
    debug_assert!(!decision.is_empty());
    debug_assert!(!input.operation.is_empty());
    molten_preserves_core::build::record("consensus-engine-epoch-gate-v1", vec![
        molten_preserves_core::build::string(super::CONSENSUS_ENGINE_EPOCH_GATE_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(decision)]),
        molten_preserves_core::build::record("operation", vec![molten_preserves_core::build::string(&input.operation)]),
        molten_preserves_core::build::record("active-profile", vec![molten_preserves_core::build::string(
            &input.active_profile,
        )]),
        molten_preserves_core::build::record("active-epoch", vec![molten_preserves_core::build::u64_value(
            input.active_engine_epoch,
        )]),
        molten_preserves_core::build::record("presented-profile", vec![molten_preserves_core::build::string(
            &input.presented_profile,
        )]),
        molten_preserves_core::build::record("presented-epoch", vec![molten_preserves_core::build::u64_value(
            input.presented_engine_epoch,
        )]),
        molten_preserves_core::build::record("activation", vec![molten_preserves_core::build::optional_ref_value(
            input.activation_receipt_ref.as_deref(),
        )]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::refs_sequence(
            diagnostics,
        )]),
        molten_preserves_core::build::checks_value(&[
            ("active-engine-epoch-bound", decision),
            ("stale-writer-fenced", super::pass_or_deny(!is_stale)),
            ("target-read-activation", super::pass_or_deny(!is_inactive)),
        ]),
    ])
}

const ENGINE_EPOCH_GATE_SPEC: crate::roster::columns::ReceiptEnvelopeSpec =
    crate::roster::columns::ReceiptEnvelopeSpec {
        label: "consensus-engine-epoch-gate-v1",
        arity: super::CONSENSUS_ENGINE_EPOCH_GATE_FIELD_COUNT,
        shape_error: "expected <consensus-engine-epoch-gate-v1 ...>",
        schema: super::CONSENSUS_ENGINE_EPOCH_GATE_SCHEMA,
        schema_field: "consensus engine epoch gate schema",
        checks_index: 9,
        required_check: "active-engine-epoch-bound",
        check_context: "consensus engine epoch gate",
        diagnostics_index: 8,
    };

pub fn parse_consensus_engine_epoch_gate(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::roster::denial::Result<super::types::ConsensusEngineEpochGateReceipt> {
    let parsed = crate::roster::columns::parse_receipt_envelope(value, &ENGINE_EPOCH_GATE_SPEC, |_| Ok(()))?;
    Ok(super::types::ConsensusEngineEpochGateReceipt {
        receipt_ref: parsed.receipt_ref,
        decision: parsed.decision,
        diagnostics: parsed.diagnostics,
        value: parsed.value,
    })
}
