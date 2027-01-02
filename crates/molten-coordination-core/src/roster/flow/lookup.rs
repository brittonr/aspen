//! Reads of the committed registry state and their v2 read receipts.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
struct ReadReceiptValueInput<'a> {
    decision: &'a str,
    group_ref: &'a str,
    state_ref: &'a str,
    committed_term: u64,
    committed_index: u64,
    namespace: &'a str,
    name: &'a str,
    target_ref: Option<&'a str>,
    read_consistency_mode: &'a str,
    committed_read_predicate_ref: Option<&'a str>,
    authority_refs: &'a [String],
    resource_refs: &'a [String],
    diagnostics: &'a [String],
}

/// The refs a normalized engine receipt takes from a v2 read receipt.
pub(crate) struct ReadReceiptFields {
    pub(crate) group_ref: String,
    pub(crate) state_ref: String,
    pub(crate) committed_read_predicate_ref: Option<String>,
}

// r[impl molten.consensus.read_consistency_modes]
// r[impl molten.consensus.linearizable_reads]
/// Reads one entry from the committed state of this in-process registry instance.
///
/// The registry has no replicas and takes no read index, so a `linearizable` read is denied with
/// [`IN_PROCESS_REGISTRY_LINEARIZABLE_UNSUPPORTED`]. A `local-committed` read binds the instance's
/// committed state through a `registry-committed-read` predicate receipt; a `local-stale` read is
/// non-authoritative.
pub fn read_control_registry(
    input: &super::types::ControlRegistryReadInput<'_>,
) -> super::denial::Result<super::types::RaftReadReceipt> {
    super::screening::validate_read_consistency_mode(&input.read_consistency_mode)?;
    let runtime = input.runtime;
    let state = &runtime.state;
    let mut diagnostics = read_evidence_diagnostics(input);
    super::screening::validate_refs(&input.authority_refs, "raft read authority ref")?;
    super::screening::validate_refs(&input.resource_refs, "raft read resource ref")?;
    let target = super::standing::find_entry(state, super::standing::RegistryEntryKey {
        namespace: &input.namespace,
        name: &input.name,
    })
    .map(|entry| entry.target_ref.clone());
    if target.is_none() {
        diagnostics.push("control registry entry not found".to_owned());
    }
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let predicate = committed_read_predicate(input, decision)?;
    debug_assert!(!input.read_consistency_mode.is_empty());
    debug_assert_eq!(decision == "pass", diagnostics.is_empty());
    let receipt = read_receipt_value(&ReadReceiptValueInput {
        decision,
        group_ref: &runtime.manifest.manifest_ref,
        state_ref: &state.state_ref,
        committed_term: runtime.term,
        committed_index: runtime.committed_index,
        namespace: &input.namespace,
        name: &input.name,
        target_ref: target.as_deref(),
        read_consistency_mode: &input.read_consistency_mode,
        committed_read_predicate_ref: predicate.as_ref().map(|value| value.predicate_ref.as_str()),
        authority_refs: &input.authority_refs,
        resource_refs: &input.resource_refs,
        diagnostics: &diagnostics,
    });
    Ok(super::types::RaftReadReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(&receipt),
        decision: decision.to_owned(),
        read_consistency_mode: input.read_consistency_mode.clone(),
        target_ref: target,
        diagnostics,
        value: receipt,
    })
}

fn read_evidence_diagnostics(input: &super::types::ControlRegistryReadInput<'_>) -> Vec<String> {
    let denials = [
        (
            input.read_consistency_mode == crate::vocab::READ_CONSISTENCY_LINEARIZABLE,
            super::IN_PROCESS_REGISTRY_LINEARIZABLE_UNSUPPORTED,
        ),
        (input.authority_refs.is_empty(), "missing read authority evidence"),
        (input.resource_refs.is_empty(), "missing read resource evidence"),
    ];
    denials.iter().filter(|(is_denied, _)| *is_denied).map(|(_, text)| (*text).to_owned()).collect()
}

/// A passing `local-committed` read binds the committed state through a predicate receipt.
fn committed_read_predicate(
    input: &super::types::ControlRegistryReadInput<'_>,
    decision: &str,
) -> super::denial::Result<Option<super::types::RaftPredicateReceipt>> {
    if decision != "pass" || input.read_consistency_mode != crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED {
        return Ok(None);
    }
    let runtime = input.runtime;
    let value = super::receipts::predicate_receipt_value(&super::receipts::PredicateReceiptInput {
        predicate: "registry-committed-read",
        decision,
        group_ref: &runtime.manifest.manifest_ref,
        term: runtime.term,
        index: runtime.committed_index,
        subjects: core::slice::from_ref(&runtime.state.state_ref),
        diagnostics: &[],
        checks: &[
            (super::IN_PROCESS_REGISTRY_CHECK, "pass"),
            ("committed-state-bound", "pass"),
        ],
    })?;
    debug_assert_eq!(decision, "pass");
    debug_assert_eq!(input.read_consistency_mode, crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED);
    super::decoding::parse_predicate_receipt(&value).map(Some)
}

/// Encodes a v2 read receipt. v1 named a `read-index-predicate` and a `read-index-bound` check
/// although the in-process registry never takes a read index; v2 binds the instance's committed
/// state instead.
fn read_receipt_value(input: &ReadReceiptValueInput<'_>) -> molten_preserves_core::model::PackedValue {
    let committed_state_check = if input.read_consistency_mode == crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED {
        input.decision
    } else {
        "diagnostic"
    };
    let local_stale_check = if input.read_consistency_mode == crate::vocab::READ_CONSISTENCY_LOCAL_STALE {
        "pass"
    } else {
        "diagnostic"
    };
    debug_assert!(!input.decision.is_empty());
    debug_assert!(!input.read_consistency_mode.is_empty());
    molten_preserves_core::build::record("raft-read-receipt-v2", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RAFT_READ_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(input.decision)]),
        molten_preserves_core::build::record("group", vec![molten_preserves_core::build::string(input.group_ref)]),
        molten_preserves_core::build::record("state", vec![molten_preserves_core::build::string(input.state_ref)]),
        molten_preserves_core::build::record("committed-term", vec![molten_preserves_core::build::u64_value(
            input.committed_term,
        )]),
        molten_preserves_core::build::record("committed-index", vec![molten_preserves_core::build::u64_value(
            input.committed_index,
        )]),
        molten_preserves_core::build::record("namespace", vec![molten_preserves_core::build::string(input.namespace)]),
        molten_preserves_core::build::record("name", vec![molten_preserves_core::build::string(input.name)]),
        molten_preserves_core::build::record("target", vec![molten_preserves_core::build::optional_ref_value(
            input.target_ref,
        )]),
        molten_preserves_core::build::record("read-consistency", vec![molten_preserves_core::build::string(
            input.read_consistency_mode,
        )]),
        molten_preserves_core::build::record("committed-read-predicate", vec![
            molten_preserves_core::build::optional_ref_value(input.committed_read_predicate_ref),
        ]),
        molten_preserves_core::build::record("authority", vec![molten_preserves_core::build::refs_sequence(
            input.authority_refs,
        )]),
        molten_preserves_core::build::record("resource", vec![molten_preserves_core::build::refs_sequence(
            input.resource_refs,
        )]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::refs_sequence(
            input.diagnostics,
        )]),
        molten_preserves_core::build::checks_value(&[
            ("read-consistency-declared", "pass"),
            ("committed-state-bound", committed_state_check),
            ("local-stale-non-authoritative", local_stale_check),
            ("authority-resource-gated", "pass"),
        ]),
    ])
}

pub(crate) fn read_receipt_fields(
    value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<ReadReceiptFields> {
    let fields = super::columns::record_fields_or(
        value,
        crate::roster::screening::RegistryLabel("raft-read-receipt-v2"),
        15,
        "expected <raft-read-receipt-v2 ...>",
    )?;
    super::columns::require_schema(
        &fields[0],
        molten_preserves_core::schema::RAFT_READ_RECEIPT_SCHEMA,
        crate::roster::screening::RegistryLabel("raft read receipt schema"),
    )?;
    Ok(ReadReceiptFields {
        group_ref: super::columns::record_ref(&fields[2], "group")?,
        state_ref: super::columns::record_ref(&fields[3], "state")?,
        committed_read_predicate_ref: super::columns::record_optional_ref(&fields[10], "committed-read-predicate")?,
    })
}
