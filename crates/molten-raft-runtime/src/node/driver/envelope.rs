//! Outbound Raft envelope framing and hard-state snapshot construction for
//! [`super::RuntimeDriver`].

use std::collections::BTreeMap;

use molten_raft_core::model::Message;
use molten_raft_core::model::ReplicaMessageEnvelope;
use molten_raft_core::model::ReplicaRejoin;
use molten_raft_core::model::ReplicaState;

use super::RuntimeDriver;
use crate::node::BootstrapMode;
use crate::node::backend::RaftStorageBackend;
use crate::node::backend::RaftTransportBackend;
use crate::store::PersistedHardState;
use crate::store::PersistedRebuildCause;
use crate::wire::GenesisSeedPayload;
use crate::wire::RuntimeFrame;

impl<S: RaftStorageBackend, T: RaftTransportBackend> RuntimeDriver<S, T> {
    pub(super) fn send_envelope(&self, envelope: ReplicaMessageEnvelope) {
        let mut command_payloads = BTreeMap::new();
        if let Message::AppendEntries { ref entries, .. } = envelope.message {
            for entry in entries {
                if !entry.is_leader_noop()
                    && let Some(bytes) = self.payloads.get(&entry.command_ref)
                {
                    command_payloads.insert(entry.command_ref.clone(), bytes.clone());
                }
            }
        }
        let snapshot_bytes = if matches!(envelope.message, Message::InstallSnapshot { .. }) {
            self.pending_snapshot_bytes.clone().or_else(|| self.store.load_snapshot_bytes().ok().flatten())
        } else {
            None
        };
        let genesis_seed = if matches!(self.config.bootstrap_mode, BootstrapMode::GenesisSeed { .. })
            && self.seeded
            && matches!(envelope.message, Message::AppendEntries { .. })
            && !self.peers_known_seeded.contains(&envelope.to)
        {
            let persisted_seed = if self.has_genesis_seed {
                self.store.load_genesis_seed().ok().flatten()
            } else {
                None
            };
            persisted_seed.or_else(|| {
                let snap = self.replica.snapshot.as_ref()?;
                let bytes =
                    self.pending_snapshot_bytes.clone().or_else(|| self.store.load_snapshot_bytes().ok().flatten())?;
                Some(GenesisSeedPayload {
                    snapshot_index: snap.last_included_index,
                    snapshot_term: snap.last_included_term,
                    application_state_ref: snap.application_state_ref.clone(),
                    bytes,
                })
            })
        } else {
            None
        };
        let frame = RuntimeFrame {
            envelope,
            command_payloads,
            snapshot_bytes,
            sender_seeded: self.seeded,
            bootstrap_seed: self.is_bootstrap_seed,
            genesis_seed,
        };
        self.transport.send(&frame);
    }

    pub(super) fn hard_state_snapshot(
        &self,
        term: u64,
        voted_for: Option<String>,
        recovery_required: bool,
    ) -> PersistedHardState {
        self.hard_state_snapshot_for(&self.replica, term, voted_for, recovery_required)
    }

    pub(super) fn hard_state_snapshot_for(
        &self,
        replica: &ReplicaState,
        term: u64,
        voted_for: Option<String>,
        recovery_required: bool,
    ) -> PersistedHardState {
        let rebuild_cause = match &replica.rejoin {
            ReplicaRejoin::Rebuilding(rebuild) => Some(PersistedRebuildCause::from(rebuild.cause)),
            _ => None,
        };
        let active_fence = self.term_fence.as_ref().filter(|f| f.term == term);
        PersistedHardState {
            current_term: term,
            voted_for,
            commit_index: replica.commit_index,
            last_applied: self.verified_last_applied,
            highest_fencing_token: self.highest_fencing_token,
            recovery_required,
            rebuild_cause,
            seeded: self.seeded,
            is_bootstrap_seed: self.is_bootstrap_seed,
            applied_commits: self.applied_commits,
            term_start_index: active_fence.map(|f| f.term_start_index),
            term_start_entry_ref: active_fence.map(|f| f.commit_receipt_ref.clone()),
            term_fencing_token: active_fence.map(|f| f.token),
        }
    }
}
