//! Decoders of the registry's log entries and commit, registry and predicate receipts. Each
//! accepts only the current record version.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(crate) fn parse_raft_log_entry(
    value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<super::types::RaftLogEntry> {
    let fields = super::columns::record_fields_or(
        value,
        crate::roster::screening::RegistryLabel("raft-log-entry-v1"),
        9,
        "expected <raft-log-entry-v1 ...>",
    )?;
    super::columns::require_schema(
        &fields[0],
        molten_preserves_core::schema::RAFT_LOG_ENTRY_SCHEMA,
        crate::roster::screening::RegistryLabel("raft log entry schema"),
    )?;
    let command = super::columns::record_value(&fields[6], "command")?;
    super::columns::require_check(
        &super::columns::parse_checks(&fields[8])?,
        "append-consistency",
        crate::roster::screening::RegistryLabel("raft log entry"),
    )?;
    let entry_ref = molten_preserves_core::build::canonical_hash(value);
    debug_assert_eq!(fields.len(), 9);
    debug_assert!(!entry_ref.is_empty());
    Ok(super::types::RaftLogEntry {
        entry_ref,
        group_ref: super::columns::record_ref(&fields[1], "group")?,
        term: super::columns::record_u64(&fields[2], "term")?,
        index: super::columns::record_u64(&fields[3], "index")?,
        prior_log_ref: super::columns::record_optional_ref(&fields[4], "prior-log")?,
        command_ref: super::columns::record_ref(&fields[5], "command-ref")?,
        command,
        append_predicate_ref: super::columns::record_ref(&fields[7], "append-predicate")?,
        value: value.clone(),
    })
}

pub(crate) fn parse_commit_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<super::types::RaftCommitReceipt> {
    let fields = super::columns::record_fields_or(
        value,
        crate::roster::screening::RegistryLabel("raft-commit-receipt-v2"),
        11,
        "expected <raft-commit-receipt-v2 ...>",
    )?;
    super::columns::require_schema(
        &fields[0],
        molten_preserves_core::schema::RAFT_COMMIT_RECEIPT_SCHEMA,
        crate::roster::screening::RegistryLabel("raft commit receipt schema"),
    )?;
    let receipt_ref = molten_preserves_core::build::canonical_hash(value);
    debug_assert_eq!(fields.len(), 11);
    debug_assert!(!receipt_ref.is_empty());
    Ok(super::types::RaftCommitReceipt {
        receipt_ref,
        decision: super::columns::record_string(&fields[1], "decision")?,
        group_ref: super::columns::record_ref(&fields[2], "group")?,
        term: super::columns::record_u64(&fields[3], "term")?,
        index: super::columns::record_u64(&fields[4], "index")?,
        command_ref: super::columns::record_ref(&fields[5], "command")?,
        log_entry_ref: super::columns::record_optional_ref(&fields[6], "log-entry")?,
        value: value.clone(),
    })
}

pub(crate) fn parse_registry_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<super::types::ControlRegistryReceipt> {
    let fields = super::columns::record_fields_or(
        value,
        crate::roster::screening::RegistryLabel("control-registry-receipt-v1"),
        15,
        "expected <control-registry-receipt-v1 ...>",
    )?;
    super::columns::require_schema(
        &fields[0],
        molten_preserves_core::schema::CONTROL_REGISTRY_RECEIPT_SCHEMA,
        crate::roster::screening::RegistryLabel("control registry receipt schema"),
    )?;
    let receipt_ref = molten_preserves_core::build::canonical_hash(value);
    debug_assert_eq!(fields.len(), 15);
    debug_assert!(!receipt_ref.is_empty());
    Ok(super::types::ControlRegistryReceipt {
        receipt_ref,
        decision: super::columns::record_string(&fields[1], "decision")?,
        operation: super::columns::record_string(&fields[2], "operation")?,
        command_ref: super::columns::record_ref(&fields[3], "command")?,
        state_before_ref: super::columns::record_ref(&fields[5], "state-before")?,
        state_after_ref: super::columns::record_optional_ref(&fields[6], "state-after")?,
        duplicate: super::columns::record_bool(&fields[9], "duplicate")?,
        diagnostics: super::columns::parse_string_sequence(&fields[13], "diagnostics")?,
        value: value.clone(),
    })
}

pub(crate) fn parse_predicate_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<super::types::RaftPredicateReceipt> {
    let fields = super::columns::record_fields_or(
        value,
        crate::roster::screening::RegistryLabel("raft-predicate-receipt-v2"),
        9,
        "expected <raft-predicate-receipt-v2 ...>",
    )?;
    super::columns::require_schema(
        &fields[0],
        molten_preserves_core::schema::RAFT_PREDICATE_RECEIPT_SCHEMA,
        crate::roster::screening::RegistryLabel("raft predicate receipt schema"),
    )?;
    super::columns::require_check(
        &super::columns::parse_checks(&fields[8])?,
        super::IN_PROCESS_REGISTRY_CHECK,
        crate::roster::screening::RegistryLabel("raft predicate receipt"),
    )?;
    let predicate_ref = molten_preserves_core::build::canonical_hash(value);
    debug_assert_eq!(fields.len(), 9);
    debug_assert!(!predicate_ref.is_empty());
    Ok(super::types::RaftPredicateReceipt {
        predicate_ref,
        predicate: super::columns::record_string(&fields[1], "predicate")?,
        decision: super::columns::record_string(&fields[2], "decision")?,
        value: value.clone(),
    })
}
