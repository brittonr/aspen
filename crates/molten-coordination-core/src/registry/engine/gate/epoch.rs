//! Engine-epoch fencing: only the active engine at its active epoch, or a target epoch activated by
//! a committed switchover receipt, may act.

use crate::registry::MAX_RAFT_DIAGNOSTICS;
use crate::registry::error::Result;
use crate::registry::fields::parse_checks;
use crate::registry::fields::parse_string_sequence;
use crate::registry::fields::record_fields_or;
use crate::registry::fields::record_string;
use crate::registry::fields::require_check;
use crate::registry::fields::require_schema;
use crate::registry::validate::ensure_count_at_most;
use crate::registry::validate::require_optional_ref;
use crate::registry::validate::validate_algorithm_name;
use crate::registry::validate::validate_non_empty;

// r[impl molten.consensus.engine_switchover_fencing]
// r[impl molten.coordination.no_std_coordination_and_registry_kernel]
pub fn consensus_engine_epoch_gate(
    input: &super::types::ConsensusEngineEpochGateInput,
) -> Result<super::types::ConsensusEngineEpochGateReceipt> {
    validate_epoch_gate_input(input)?;
    let diagnostics = epoch_gate_diagnostics(input);
    ensure_count_at_most(diagnostics.len(), MAX_RAFT_DIAGNOSTICS, "consensus engine epoch diagnostics")?;
    let decision = super::pass_or_deny(diagnostics.is_empty());
    let value = consensus_engine_epoch_gate_value(input, decision, &diagnostics);
    Ok(super::types::ConsensusEngineEpochGateReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(&value),
        decision: decision.to_owned(),
        diagnostics,
        value,
    })
}

fn validate_epoch_gate_input(input: &super::types::ConsensusEngineEpochGateInput) -> Result<()> {
    validate_non_empty(&input.operation, "consensus engine epoch gate operation")?;
    validate_algorithm_name(&input.active_profile)?;
    validate_algorithm_name(&input.presented_profile)?;
    require_optional_ref(input.activation_receipt_ref.as_deref(), "engine activation receipt ref")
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
    diagnostics
}

fn consensus_engine_epoch_gate_value(
    input: &super::types::ConsensusEngineEpochGateInput,
    decision: &str,
    diagnostics: &[String],
) -> molten_preserves_core::model::PackedValue {
    let is_stale = diagnostics.iter().any(|value| value.contains("stale engine epoch"));
    let is_inactive = diagnostics.iter().any(|value| value.contains("not activated"));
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

pub fn parse_consensus_engine_epoch_gate(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<super::types::ConsensusEngineEpochGateReceipt> {
    let fields = record_fields_or(
        value,
        "consensus-engine-epoch-gate-v1",
        super::CONSENSUS_ENGINE_EPOCH_GATE_FIELD_COUNT,
        "expected <consensus-engine-epoch-gate-v1 ...>",
    )?;
    require_schema(&fields[0], super::CONSENSUS_ENGINE_EPOCH_GATE_SCHEMA, "consensus engine epoch gate schema")?;
    require_check(&parse_checks(&fields[9])?, "active-engine-epoch-bound", "consensus engine epoch gate")?;
    Ok(super::types::ConsensusEngineEpochGateReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(value),
        decision: record_string(&fields[1], "decision")?,
        diagnostics: parse_string_sequence(&fields[8], "diagnostics")?,
        value: value.clone(),
    })
}
