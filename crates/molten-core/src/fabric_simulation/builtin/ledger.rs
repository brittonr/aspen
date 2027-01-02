use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn apply_transaction(
    state: &TransactionalKeyValueState,
    operation: &TransactionalKeyValueOperation,
) -> Result<ReferenceServiceTransition, ReferenceServiceIssue> {
    let mut next = state.clone();
    let decision = match operation {
        TransactionalKeyValueOperation::Commit {
            expected_version,
            writes,
        } => {
            validate_writes(writes)?;
            if *expected_version != state.version {
                ReferenceTransitionDecision::Conflict
            } else {
                next.version =
                    next.version.checked_add(VERSION_INCREMENT).ok_or(ReferenceServiceIssue::VersionOverflow)?;
                for (key, value_ref) in writes {
                    next.values.insert(key.clone(), value_ref.clone());
                }
                ReferenceTransitionDecision::Applied
            }
        }
        TransactionalKeyValueOperation::Recover {
            checkpoint_version,
            checkpoint_values,
        } => {
            validate_writes(
                &checkpoint_values.iter().map(|(key, value)| (key.clone(), value.clone())).collect::<Vec<_>>(),
            )?;
            next.version = *checkpoint_version;
            next.values = checkpoint_values.clone();
            next.recovered_version = Some(*checkpoint_version);
            ReferenceTransitionDecision::Applied
        }
    };
    debug_assert!(decision != ReferenceTransitionDecision::Conflict || next.version == state.version);
    debug_assert!(!super::REQUIRED_SIMULATION_PORT_CLASSES.is_empty());
    let next_state = ReferenceServiceState::TransactionalKeyValue(next);
    Ok(reference_transition(next_state, decision, super::REQUIRED_SIMULATION_PORT_CLASSES.to_vec(), vec![
        "transaction-version-monotonic",
        "conflict-does-not-mutate",
    ]))
}

pub(super) fn apply_log(
    state: &ReplicatedLogState,
    operation: &ReplicatedLogOperation,
) -> Result<ReferenceServiceTransition, ReferenceServiceIssue> {
    let mut next = state.clone();
    let decision = match operation {
        ReplicatedLogOperation::Append { payload_ref } => {
            validate_reference(crate::shared::FieldTag("log-payload-ref"), payload_ref)?;
            let sequence = next.next_sequence;
            next.next_sequence = next
                .next_sequence
                .checked_add(LOG_OFFSET_INCREMENT)
                .ok_or(ReferenceServiceIssue::LogOffsetOverflow)?;
            next.entries.push(ReplicatedLogEntry {
                sequence,
                payload_ref: payload_ref.clone(),
            });
            ReferenceTransitionDecision::Applied
        }
        ReplicatedLogOperation::ReplicateThrough { sequence } => {
            if !next.entries.iter().any(|entry| entry.sequence == *sequence) {
                return Err(ReferenceServiceIssue::UnknownLogOffset(*sequence));
            }
            next.replicated_through = Some(*sequence);
            ReferenceTransitionDecision::Applied
        }
        ReplicatedLogOperation::RetainFrom { sequence } => {
            if next.replicated_through.is_none_or(|replicated| *sequence > replicated) {
                return Err(ReferenceServiceIssue::RetentionBeyondReplication {
                    retained_from: *sequence,
                    replicated_through: next.replicated_through,
                });
            }
            next.entries.retain(|entry| entry.sequence >= *sequence);
            next.retained_from = *sequence;
            ReferenceTransitionDecision::Applied
        }
        ReplicatedLogOperation::Recover {
            entries,
            replicated_through,
        } => {
            validate_log_entries(entries)?;
            next.entries = entries.clone();
            next.next_sequence = match entries.last() {
                None => INITIAL_LOG_OFFSET,
                Some(entry) => {
                    entry.sequence.checked_add(LOG_OFFSET_INCREMENT).ok_or(ReferenceServiceIssue::LogOffsetOverflow)?
                }
            };
            next.retained_from = entries.first().map_or(INITIAL_LOG_OFFSET, |entry| entry.sequence);
            next.replicated_through = *replicated_through;
            ReferenceTransitionDecision::Applied
        }
    };
    debug_assert_eq!(decision, ReferenceTransitionDecision::Applied);
    debug_assert!(next.entries.iter().all(|entry| entry.sequence >= next.retained_from));
    let next_state = ReferenceServiceState::ReplicatedLog(next);
    Ok(reference_transition(next_state, decision, super::REQUIRED_SIMULATION_PORT_CLASSES.to_vec(), vec![
        "log-offsets-contiguous",
        "retention-follows-replication",
    ]))
}

fn validate_writes(writes: &[(String, String)]) -> Result<(), ReferenceServiceIssue> {
    let mut keys = alloc::collections::BTreeSet::new();
    for (key, value_ref) in writes {
        validate_identifier(crate::shared::FieldTag("transaction-key"), key)?;
        validate_reference(crate::shared::FieldTag("transaction-value-ref"), value_ref)?;
        if !keys.insert(key.clone()) {
            return Err(ReferenceServiceIssue::DuplicateWriteKey(key.clone()));
        }
    }
    Ok(())
}

fn validate_log_entries(entries: &[ReplicatedLogEntry]) -> Result<(), ReferenceServiceIssue> {
    let mut expected = entries.first().map_or(INITIAL_LOG_OFFSET, |entry| entry.sequence);
    for entry in entries {
        validate_reference(crate::shared::FieldTag("log-entry-ref"), &entry.payload_ref)?;
        if entry.sequence != expected {
            return Err(ReferenceServiceIssue::LogOffsetGap {
                expected,
                actual: entry.sequence,
            });
        }
        expected = expected.checked_add(LOG_OFFSET_INCREMENT).ok_or(ReferenceServiceIssue::LogOffsetOverflow)?;
    }
    Ok(())
}
