//! Committed entry application and periodic/genesis snapshot creation for [`super::NodeDriver`].

use molten_raft_core::identity::ReplicaIdentity as _;

use crate::member::backend::RaftStorageBackend;
use crate::member::backend::RaftTransportBackend;

pub(in crate::member) fn committed_entries<S: RaftStorageBackend, T: RaftTransportBackend>(
    driver: &mut super::NodeDriver<S, T>,
    entries: &[molten_raft_core::model::ReplicatedEntry],
) -> Result<(), crate::member::NodeError> {
    for entry in entries {
        if let Some(err) = driver.halted_error() {
            return Err(err);
        }
        if entry.is_leader_noop() {
            leader_noop(driver, entry)?;
        } else {
            command_entry(driver, entry)?;
        }
    }
    Ok(())
}

fn leader_noop<S: RaftStorageBackend, T: RaftTransportBackend>(
    driver: &mut super::NodeDriver<S, T>,
    entry: &molten_raft_core::model::ReplicatedEntry,
) -> Result<(), crate::member::NodeError> {
    if let Ok(token) = crate::member::compute_fencing_token(molten_raft_core::model::LogPosition {
        index: entry.index,
        term: entry.term,
    }) && let Ok(entry_ref) = driver.identity.entry_ref(entry)
    {
        if token > driver.highest_fencing_token {
            driver.highest_fencing_token = token;
        }
        driver.term_fence = Some(crate::member::TermFence {
            term: entry.term,
            term_start_index: entry.index,
            token,
            commit_receipt_ref: entry_ref,
        });
    }
    let prev_applied = driver.verified_last_applied;
    driver.verified_last_applied = entry.index;
    driver.replica.last_applied = entry.index;
    let hard = super::envelope::hard_state_snapshot(
        driver,
        driver.replica.current_term,
        driver.replica.voted_for.clone(),
        matches!(driver.replica.rejoin, molten_raft_core::model::ReplicaRejoin::Recovering(_)),
    );
    if let Err(err) = driver.store.save_hard_state(&hard) {
        driver.verified_last_applied = prev_applied;
        driver.replica.last_applied = prev_applied;
        driver.halt_on_storage_error(&err);
        return Err(err);
    }
    debug_assert_eq!(driver.verified_last_applied, entry.index);
    debug_assert_eq!(driver.replica.last_applied, entry.index);
    Ok(())
}

fn resolve_entry_fence<S: RaftStorageBackend, T: RaftTransportBackend>(
    driver: &mut super::NodeDriver<S, T>,
    entry: &molten_raft_core::model::ReplicatedEntry,
) -> Result<(u64, String), crate::member::NodeError> {
    if let Some(active) = driver.term_fence.as_ref().filter(|f| f.term == entry.term) {
        return Ok((active.token, active.commit_receipt_ref.clone()));
    }
    match crate::member::compute_fencing_token(molten_raft_core::model::LogPosition {
        index: entry.index,
        term: entry.term,
    }) {
        Ok(token) => {
            if token > driver.highest_fencing_token {
                driver.highest_fencing_token = token;
            }
            let entry_ref = driver.identity.entry_ref(entry).unwrap_or_default();
            debug_assert!(driver.highest_fencing_token >= token);
            debug_assert!(token >= 1);
            Ok((token, entry_ref))
        }
        Err(err) => {
            let halted_err = driver.halt_on_apply_error(err.to_string());
            if let Some(pending) = driver.pending_proposals.remove(&entry.request_ref) {
                driver.send_reply(pending.reply, Err(halted_err.clone()));
            }
            Err(halted_err)
        }
    }
}

fn command_entry<S: RaftStorageBackend, T: RaftTransportBackend>(
    driver: &mut super::NodeDriver<S, T>,
    entry: &molten_raft_core::model::ReplicatedEntry,
) -> Result<(), crate::member::NodeError> {
    let (fence, commit_receipt_ref) = resolve_entry_fence(driver, entry)?;
    let Some(payload) = driver.payloads.get(&entry.command_ref).cloned() else {
        let msg = format!("missing command payload for committed entry {} ({})", entry.index, entry.command_ref);
        let err = driver.halt_on_apply_error(msg);
        if let Some(pending) = driver.pending_proposals.remove(&entry.request_ref) {
            driver.send_reply(pending.reply, Err(err.clone()));
        }
        return Err(err);
    };
    let response = match driver.state_machine.apply(
        crate::member::ApplyMetadata {
            log_index: entry.index,
            term: entry.term,
            fencing_token: fence,
        },
        &payload,
    ) {
        Ok(response) => response,
        Err(msg) => {
            // Fail-closed halt on apply error: do NOT increment `applied_commits`,
            // do NOT advance `last_applied`, and do NOT persist a skipped index.
            let err = driver.halt_on_apply_error(format!("state machine apply failed at {}: {msg}", entry.index));
            if let Some(pending) = driver.pending_proposals.remove(&entry.request_ref) {
                driver.send_reply(pending.reply, Err(err.clone()));
            }
            return Err(err);
        }
    };
    let prev_applied = driver.verified_last_applied;
    let prev_commits = driver.applied_commits;
    driver.applied_commits = driver.applied_commits.saturating_add(1);
    driver.verified_last_applied = entry.index;
    driver.replica.last_applied = entry.index;
    let hard = super::envelope::hard_state_snapshot(
        driver,
        driver.replica.current_term,
        driver.replica.voted_for.clone(),
        matches!(driver.replica.rejoin, molten_raft_core::model::ReplicaRejoin::Recovering(_)),
    );
    if let Err(err) = driver.store.save_hard_state(&hard) {
        driver.applied_commits = prev_commits;
        driver.verified_last_applied = prev_applied;
        driver.replica.last_applied = prev_applied;
        driver.halt_on_storage_error(&err);
        if let Some(pending) = driver.pending_proposals.remove(&entry.request_ref) {
            driver.send_reply(pending.reply, Err(err.clone()));
        }
        return Err(err);
    }
    if let Some(pending) = driver.pending_proposals.remove(&entry.request_ref) {
        driver.send_reply(
            pending.reply,
            Ok(crate::member::CommitOutcome {
                leader_node: driver.replica.node_id.clone(),
                term: entry.term,
                log_index: entry.index,
                fencing_token: fence,
                commit_receipt_ref,
                command_ref: entry.command_ref.clone(),
                response,
            }),
        );
    }
    debug_assert_eq!(driver.verified_last_applied, entry.index);
    debug_assert_eq!(driver.replica.last_applied, entry.index);
    Ok(())
}

pub(super) fn maybe_create_snapshot<S: RaftStorageBackend, T: RaftTransportBackend>(
    driver: &mut super::NodeDriver<S, T>,
) {
    let is_genesis_due = driver.needs_genesis_snapshot
        && driver.replica.role == molten_raft_core::model::ReplicaRole::Leader
        && driver.replica.quorum_confirmed_term == Some(driver.replica.current_term)
        && driver.replica.last_applied >= 1;
    if !is_genesis_due && !molten_raft_core::transition::is_snapshot_due(&driver.replica) {
        return;
    }
    match driver.state_machine.create_snapshot() {
        Ok(bytes) => {
            let application_state_ref = crate::naming::content_ref_bytes(&bytes);
            if is_genesis_due {
                let hard = super::envelope::hard_state_snapshot(
                    driver,
                    driver.replica.current_term,
                    driver.replica.voted_for.clone(),
                    matches!(driver.replica.rejoin, molten_raft_core::model::ReplicaRejoin::Recovering(_)),
                );
                if let Err(err) = driver.store.save_genesis_seed_parts(
                    crate::storage::GenesisSeedParts {
                        position: molten_raft_core::model::LogPosition {
                            index: driver.replica.last_applied,
                            term: driver.replica.current_term,
                        },
                        application_state_ref: &application_state_ref,
                        bytes: &bytes,
                    },
                    &hard,
                ) {
                    driver.halt_on_storage_error(&err);
                    return;
                }
                driver.has_genesis_seed = true;
            }
            driver.pending_snapshot_bytes = Some(bytes);
            driver.needs_genesis_snapshot = false;
            driver.step(molten_raft_core::model::ReplicaEvent::CreateSnapshot { application_state_ref });
            driver.pending_snapshot_bytes = None;
            debug_assert!(driver.pending_snapshot_bytes.is_none());
            debug_assert!(!driver.needs_genesis_snapshot);
        }
        Err(err) => {
            driver.last_error = Some(format!("create snapshot failed: {err}"));
        }
    }
}
