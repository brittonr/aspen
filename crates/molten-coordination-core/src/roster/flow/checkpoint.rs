//! Snapshots of the committed registry state and recovery from a snapshot plus a log suffix.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub fn snapshot_control_registry(
    input: &super::types::RaftSnapshotInput,
) -> super::denial::Result<super::types::RaftSnapshot> {
    let state = super::standing::parse_control_registry_state(&input.state)?;
    super::screening::require_ref(
        &input.group_ref,
        crate::roster::screening::RegistryLabel("raft snapshot group ref"),
    )?;
    super::screening::validate_refs(&input.log_refs, "raft snapshot log ref")?;
    debug_assert!(!input.group_ref.is_empty());
    debug_assert!(!state.state_ref.is_empty());
    let content_ref = state.state_ref.clone();
    let session_refs =
        state.client_sessions.iter().map(|session| session.result_command_ref.clone()).collect::<Vec<_>>();
    let value = molten_preserves_core::build::record("raft-snapshot-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RAFT_SNAPSHOT_SCHEMA),
        molten_preserves_core::build::record("group", vec![molten_preserves_core::build::string(&input.group_ref)]),
        molten_preserves_core::build::record("term", vec![molten_preserves_core::build::u64_value(input.term)]),
        molten_preserves_core::build::record("index", vec![molten_preserves_core::build::u64_value(input.index)]),
        molten_preserves_core::build::record("state-ref", vec![molten_preserves_core::build::string(&state.state_ref)]),
        molten_preserves_core::build::record("content-ref", vec![molten_preserves_core::build::string(&content_ref)]),
        molten_preserves_core::build::record("state", vec![state.value.clone()]),
        molten_preserves_core::build::record("client-sessions", vec![molten_preserves_core::build::refs_sequence(
            &session_refs,
        )]),
        molten_preserves_core::build::record("log", vec![molten_preserves_core::build::refs_sequence(&input.log_refs)]),
        molten_preserves_core::build::checks_value(&[
            ("chunk-backed-content-ref", "pass"),
            ("snapshot-state-integrity", "pass"),
        ]),
    ]);
    Ok(super::types::RaftSnapshot {
        snapshot_ref: molten_preserves_core::build::canonical_hash(&value),
        group_ref: input.group_ref.clone(),
        term: input.term,
        index: input.index,
        state,
        content_ref,
        value,
    })
}

pub fn parse_raft_snapshot(
    value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<super::types::RaftSnapshot> {
    let fields = super::columns::record_fields_or(
        value,
        crate::roster::screening::RegistryLabel("raft-snapshot-v1"),
        10,
        "expected <raft-snapshot-v1 ...>",
    )?;
    super::columns::require_schema(
        &fields[0],
        molten_preserves_core::schema::RAFT_SNAPSHOT_SCHEMA,
        crate::roster::screening::RegistryLabel("raft snapshot schema"),
    )?;
    let state = super::standing::parse_control_registry_state(&super::columns::record_value(&fields[6], "state")?)?;
    let state_ref = super::columns::record_ref(&fields[4], "state-ref")?;
    let content_ref = super::columns::record_ref(&fields[5], "content-ref")?;
    if state.state_ref != state_ref || state.state_ref != content_ref {
        return Err(super::denial::RegistryError::Denied("raft snapshot state/content ref mismatch"));
    }
    super::columns::require_check(
        &super::columns::parse_checks(&fields[9])?,
        "snapshot-state-integrity",
        crate::roster::screening::RegistryLabel("raft snapshot"),
    )?;
    debug_assert_eq!(state.state_ref, state_ref);
    debug_assert_eq!(state.state_ref, content_ref);
    Ok(super::types::RaftSnapshot {
        snapshot_ref: molten_preserves_core::build::canonical_hash(value),
        group_ref: super::columns::record_ref(&fields[1], "group")?,
        term: super::columns::record_u64(&fields[2], "term")?,
        index: super::columns::record_u64(&fields[3], "index")?,
        state,
        content_ref,
        value: value.clone(),
    })
}

pub fn recover_control_registry(
    input: &super::types::RaftRecoveryInput,
) -> super::denial::Result<super::types::RaftRecoveryReceipt> {
    let snapshot = parse_raft_snapshot(&input.snapshot)?;
    super::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: input.log_entries.len(),
            maximum: super::MAX_RAFT_ENTRIES,
        },
        "recovery log entries",
    )?;
    let mut diagnostics = Vec::with_capacity(input.log_entries.len().saturating_add(1));
    if snapshot.group_ref != input.group_ref {
        diagnostics.push("snapshot group does not match recovery group".to_owned());
    }
    let (replayed, suffix_diagnostics) = replay_log_suffix(input, &snapshot)?;
    diagnostics.extend(suffix_diagnostics);
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let restored_state_ref = (decision == "pass").then(|| snapshot.state.state_ref.clone());
    let predicate = restore_predicate_ref(input, &snapshot, decision)?;
    debug_assert!(input.log_entries.len() <= super::MAX_RAFT_ENTRIES);
    debug_assert_eq!(restored_state_ref.is_some(), decision == "pass");
    let value = molten_preserves_core::build::record("raft-recovery-receipt-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::RAFT_RECOVERY_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(decision)]),
        molten_preserves_core::build::record("group", vec![molten_preserves_core::build::string(&input.group_ref)]),
        molten_preserves_core::build::record("snapshot", vec![molten_preserves_core::build::string(
            &snapshot.snapshot_ref,
        )]),
        molten_preserves_core::build::record("restored-state", vec![molten_preserves_core::build::optional_ref_value(
            restored_state_ref.as_deref(),
        )]),
        molten_preserves_core::build::record("replayed-log", vec![molten_preserves_core::build::refs_sequence(
            &replayed,
        )]),
        molten_preserves_core::build::record("restore-predicate", vec![
            molten_preserves_core::build::optional_ref_value(predicate.as_deref()),
        ]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::refs_sequence(
            &diagnostics,
        )]),
        molten_preserves_core::build::checks_value(&[("snapshot-verified", decision), ("log-suffix-checked", "pass")]),
    ]);
    Ok(super::types::RaftRecoveryReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(&value),
        decision: decision.to_owned(),
        restored_state_ref,
        diagnostics,
        value,
    })
}

/// The entry refs of the log suffix, noting every gap after the snapshot index.
fn replay_log_suffix(
    input: &super::types::RaftRecoveryInput,
    snapshot: &super::types::RaftSnapshot,
) -> super::denial::Result<(Vec<String>, Vec<String>)> {
    let mut expected_index = snapshot.index.saturating_add(1);
    let mut replayed = Vec::with_capacity(input.log_entries.len());
    let mut diagnostics = Vec::with_capacity(input.log_entries.len());
    for entry_value in &input.log_entries {
        let entry = super::decoding::parse_raft_log_entry(entry_value)?;
        if entry.index != expected_index {
            diagnostics.push(format!("log gap at index {}; expected {expected_index}", entry.index));
        }
        expected_index = entry.index.saturating_add(1);
        replayed.push(entry.entry_ref);
    }
    Ok((replayed, diagnostics))
}

/// A passing recovery binds the snapshot and its state through a `registry-snapshot-restore`
/// predicate.
fn restore_predicate_ref(
    input: &super::types::RaftRecoveryInput,
    snapshot: &super::types::RaftSnapshot,
    decision: &str,
) -> super::denial::Result<Option<String>> {
    if decision != "pass" {
        return Ok(None);
    }
    let value = super::receipts::predicate_receipt_value(&super::receipts::PredicateReceiptInput {
        predicate: "registry-snapshot-restore",
        decision,
        group_ref: &input.group_ref,
        term: snapshot.term,
        index: snapshot.index,
        subjects: &[snapshot.snapshot_ref.clone(), snapshot.state.state_ref.clone()],
        diagnostics: &[],
        checks: &[
            (super::IN_PROCESS_REGISTRY_CHECK, "pass"),
            ("snapshot-content-ref", "pass"),
        ],
    })?;
    Ok(Some(super::decoding::parse_predicate_receipt(&value)?.predicate_ref))
}
