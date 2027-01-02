//! Outbound Raft envelope framing and hard-state snapshot construction for
//! [`super::NodeDriver`].

use crate::member::backend::RaftStorageBackend;
use crate::member::backend::RaftTransportBackend;

pub(super) fn send_message<S: RaftStorageBackend, T: RaftTransportBackend>(
    driver: &super::NodeDriver<S, T>,
    envelope: molten_raft_core::model::ReplicaMessageEnvelope,
) {
    let mut command_payloads = std::collections::BTreeMap::new();
    if let molten_raft_core::model::Message::AppendEntries { ref entries, .. } = envelope.message {
        for entry in entries {
            if !entry.is_leader_noop()
                && let Some(bytes) = driver.payloads.get(&entry.command_ref)
            {
                command_payloads.insert(entry.command_ref.clone(), bytes.clone());
            }
        }
    }
    let snapshot_bytes = if matches!(envelope.message, molten_raft_core::model::Message::InstallSnapshot { .. }) {
        driver.pending_snapshot_bytes.clone().or_else(|| driver.store.load_snapshot_bytes().ok().flatten())
    } else {
        None
    };
    let is_genesis_mode = matches!(driver.config.bootstrap_mode, crate::member::BootstrapMode::GenesisSeed { .. });
    let is_append_to_unseeded = matches!(envelope.message, molten_raft_core::model::Message::AppendEntries { .. })
        && !driver.peers_known_seeded.contains(&envelope.to);
    let genesis_seed = if is_genesis_mode && driver.seeded && is_append_to_unseeded {
        let persisted_seed = if driver.has_genesis_seed {
            driver.store.load_genesis_seed().ok().flatten()
        } else {
            None
        };
        persisted_seed.or_else(|| {
            let snap = driver.replica.snapshot.as_ref()?;
            let bytes = driver
                .pending_snapshot_bytes
                .clone()
                .or_else(|| driver.store.load_snapshot_bytes().ok().flatten())?;
            Some(crate::protocol::GenesisSeedPayload {
                snapshot_index: snap.last_included_index,
                snapshot_term: snap.last_included_term,
                application_state_ref: snap.application_state_ref.clone(),
                bytes,
            })
        })
    } else {
        None
    };
    let frame = crate::protocol::WireFrame {
        envelope,
        command_payloads,
        snapshot_bytes,
        sender_seeded: driver.seeded,
        bootstrap_seed: driver.is_bootstrap_seed,
        genesis_seed,
    };
    debug_assert_eq!(frame.sender_seeded, driver.seeded);
    debug_assert_eq!(frame.bootstrap_seed, driver.is_bootstrap_seed);
    driver.transport.send(&frame);
}

pub(super) fn hard_state_snapshot<S: RaftStorageBackend, T: RaftTransportBackend>(
    driver: &super::NodeDriver<S, T>,
    term: u64,
    voted_for: Option<String>,
    recovery_required: bool,
) -> crate::storage::PersistedHardState {
    hard_state_snapshot_for(driver, &driver.replica, term, voted_for, recovery_required)
}

pub(super) fn hard_state_snapshot_for<S: RaftStorageBackend, T: RaftTransportBackend>(
    driver: &super::NodeDriver<S, T>,
    replica: &molten_raft_core::model::ReplicaState,
    term: u64,
    voted_for: Option<String>,
    recovery_required: bool,
) -> crate::storage::PersistedHardState {
    let rebuild_cause = match &replica.rejoin {
        molten_raft_core::model::ReplicaRejoin::Rebuilding(rebuild) => {
            Some(crate::storage::PersistedRebuildCause::from(rebuild.cause))
        }
        molten_raft_core::model::ReplicaRejoin::Voter
        | molten_raft_core::model::ReplicaRejoin::Recovering(_)
        | molten_raft_core::model::ReplicaRejoin::VoteFenced { .. } => None,
    };
    let active_fence = driver.term_fence.as_ref().filter(|f| f.term == term);
    debug_assert!(active_fence.is_none_or(|f| f.term == term));
    debug_assert!(!replica.node_id.is_empty());
    crate::storage::PersistedHardState {
        current_term: term,
        voted_for,
        commit_index: replica.commit_index,
        last_applied: driver.verified_last_applied,
        highest_fencing_token: driver.highest_fencing_token,
        recovery_required,
        rebuild_cause,
        seeded: driver.seeded,
        is_bootstrap_seed: driver.is_bootstrap_seed,
        applied_commits: driver.applied_commits,
        term_start_index: active_fence.map(|f| f.term_start_index),
        term_start_entry_ref: active_fence.map(|f| f.commit_receipt_ref.clone()),
        term_fencing_token: active_fence.map(|f| f.token),
    }
}
