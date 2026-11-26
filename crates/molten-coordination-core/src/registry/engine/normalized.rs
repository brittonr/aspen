//! Engine-neutral receipts normalized from the registry's commit and read receipts.

use crate::registry::CONSENSUS_PROFILE_RAFT;
use crate::registry::CONSENSUS_PROFILE_VERSION_RAFT;
use crate::registry::error::Result;
use crate::registry::fields::parse_string_sequence;
use crate::registry::fields::record_fields_or;
use crate::registry::fields::record_optional_ref;
use crate::registry::fields::record_string;
use crate::registry::fields::record_u64;
use crate::registry::fields::require_schema;
use crate::registry::read::read_receipt_fields;
use crate::registry::types::RaftCommitReceipt;
use crate::registry::types::RaftReadReceipt;
use crate::registry::validate::require_optional_ref;
use crate::registry::validate::require_ref;
use crate::registry::validate::validate_algorithm_name;
use crate::registry::validate::validate_decision;
use crate::registry::validate::validate_diagnostic_strings;
use crate::registry::validate::validate_non_empty;
use crate::registry::validate::validate_refs;

struct ConsensusEngineReceiptValueInput<'a> {
    receipt_kind: &'a str,
    decision: &'a str,
    engine_profile: &'a str,
    profile_version: &'a str,
    engine_epoch: u64,
    group_ref: &'a str,
    operation_ref: &'a str,
    state_ref: Option<&'a str>,
    currentness_ref: Option<&'a str>,
    source_receipt_ref: Option<&'a str>,
    evidence_refs: &'a [String],
    diagnostics: &'a [String],
}

// r[impl molten.consensus.engine_interface]
// r[impl molten.consensus.engine_portable_state]
pub fn normalized_raft_commit_receipt_value(
    receipt: &RaftCommitReceipt,
    engine_epoch: u64,
) -> Result<molten_preserves_core::model::PackedValue> {
    let log_entry_ref = receipt.log_entry_ref.as_deref();
    consensus_engine_receipt_value(&ConsensusEngineReceiptValueInput {
        receipt_kind: super::NORMALIZED_RECEIPT_KIND_COMMIT,
        decision: &receipt.decision,
        engine_profile: CONSENSUS_PROFILE_RAFT,
        profile_version: CONSENSUS_PROFILE_VERSION_RAFT,
        engine_epoch,
        group_ref: &receipt.group_ref,
        operation_ref: &receipt.command_ref,
        state_ref: log_entry_ref,
        currentness_ref: log_entry_ref,
        source_receipt_ref: Some(&receipt.receipt_ref),
        evidence_refs: receipt.log_entry_ref.as_slice(),
        diagnostics: &[],
    })
}

pub fn normalized_raft_read_receipt_value(
    receipt: &RaftReadReceipt,
    engine_epoch: u64,
) -> Result<molten_preserves_core::model::PackedValue> {
    let read_fields = read_receipt_fields(&receipt.value)?;
    consensus_engine_receipt_value(&ConsensusEngineReceiptValueInput {
        receipt_kind: super::NORMALIZED_RECEIPT_KIND_READ,
        decision: &receipt.decision,
        engine_profile: CONSENSUS_PROFILE_RAFT,
        profile_version: CONSENSUS_PROFILE_VERSION_RAFT,
        engine_epoch,
        group_ref: &read_fields.group_ref,
        operation_ref: receipt.target_ref.as_deref().unwrap_or(&read_fields.state_ref),
        state_ref: Some(&read_fields.state_ref),
        currentness_ref: Some(&receipt.receipt_ref),
        source_receipt_ref: Some(&receipt.receipt_ref),
        evidence_refs: read_fields.committed_read_predicate_ref.as_slice(),
        diagnostics: &receipt.diagnostics,
    })
}

fn validate_engine_receipt_input(input: &ConsensusEngineReceiptValueInput<'_>) -> Result<()> {
    validate_decision(input.decision)?;
    validate_algorithm_name(input.engine_profile)?;
    validate_non_empty(input.profile_version, "consensus engine receipt profile version")?;
    validate_non_empty(input.receipt_kind, "consensus engine receipt kind")?;
    require_ref(input.group_ref, "consensus engine receipt group ref")?;
    require_ref(input.operation_ref, "consensus engine receipt operation ref")?;
    require_optional_ref(input.state_ref, "consensus engine receipt state ref")?;
    require_optional_ref(input.currentness_ref, "consensus engine receipt currentness ref")?;
    require_optional_ref(input.source_receipt_ref, "consensus engine source receipt ref")?;
    validate_refs(input.evidence_refs, "consensus engine receipt evidence ref")?;
    validate_diagnostic_strings(input.diagnostics, "consensus engine receipt diagnostic")
}

fn consensus_engine_receipt_value(
    input: &ConsensusEngineReceiptValueInput<'_>,
) -> Result<molten_preserves_core::model::PackedValue> {
    validate_engine_receipt_input(input)?;
    Ok(molten_preserves_core::build::record("consensus-engine-receipt-v1", vec![
        molten_preserves_core::build::string(super::CONSENSUS_ENGINE_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("kind", vec![molten_preserves_core::build::string(input.receipt_kind)]),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(input.decision)]),
        molten_preserves_core::build::record("engine-profile", vec![molten_preserves_core::build::string(
            input.engine_profile,
        )]),
        molten_preserves_core::build::record("profile-version", vec![molten_preserves_core::build::string(
            input.profile_version,
        )]),
        molten_preserves_core::build::record("engine-epoch", vec![molten_preserves_core::build::u64_value(
            input.engine_epoch,
        )]),
        molten_preserves_core::build::record("group", vec![molten_preserves_core::build::string(input.group_ref)]),
        molten_preserves_core::build::record("operation", vec![molten_preserves_core::build::string(
            input.operation_ref,
        )]),
        molten_preserves_core::build::record("state", vec![molten_preserves_core::build::optional_ref_value(
            input.state_ref,
        )]),
        molten_preserves_core::build::record("currentness", vec![molten_preserves_core::build::optional_ref_value(
            input.currentness_ref,
        )]),
        molten_preserves_core::build::record("source-receipt", vec![molten_preserves_core::build::optional_ref_value(
            input.source_receipt_ref,
        )]),
        molten_preserves_core::build::record("evidence", vec![molten_preserves_core::build::refs_sequence(
            input.evidence_refs,
        )]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::refs_sequence(
            input.diagnostics,
        )]),
    ]))
}

pub fn parse_consensus_engine_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<super::types::ConsensusEngineReceipt> {
    let fields = record_fields_or(
        value,
        "consensus-engine-receipt-v1",
        super::CONSENSUS_ENGINE_RECEIPT_FIELD_COUNT,
        "expected <consensus-engine-receipt-v1 ...>",
    )?;
    require_schema(&fields[0], super::CONSENSUS_ENGINE_RECEIPT_SCHEMA, "consensus engine receipt schema")?;
    let receipt_kind = record_string(&fields[1], "kind")?;
    let decision = record_string(&fields[2], "decision")?;
    validate_decision(&decision)?;
    Ok(super::types::ConsensusEngineReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(value),
        decision,
        receipt_kind,
        engine_profile: record_string(&fields[3], "engine-profile")?,
        profile_version: record_string(&fields[4], "profile-version")?,
        engine_epoch: record_u64(&fields[5], "engine-epoch")?,
        state_ref: record_optional_ref(&fields[8], "state")?,
        source_receipt_ref: record_optional_ref(&fields[10], "source-receipt")?,
        diagnostics: parse_string_sequence(&fields[12], "diagnostics")?,
        value: value.clone(),
    })
}
