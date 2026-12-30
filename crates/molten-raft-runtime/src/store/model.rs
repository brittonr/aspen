//! Serializable Redb persistence records and batch write descriptors for `molten-raft-runtime`.

use std::collections::BTreeMap;

use molten_raft_core::model::RebuildCause;
use molten_raft_core::model::ReplicaSnapshot;
use molten_raft_core::model::ReplicatedEntry;
use serde::Deserialize;
use serde::Serialize;

use crate::wire::GenesisSeedPayload;

/// Persisted Raft hard state and local durability boundaries.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedHardState {
    pub current_term: u64,
    pub voted_for: Option<String>,
    pub commit_index: u64,
    pub last_applied: u64,
    pub highest_fencing_token: u64,
    pub recovery_required: bool,
    pub rebuild_cause: Option<PersistedRebuildCause>,
    #[serde(default)]
    pub seeded: bool,
    #[serde(default)]
    pub is_bootstrap_seed: bool,
    #[serde(default)]
    pub applied_commits: u64,
    #[serde(default = "default_none")]
    pub term_start_index: Option<u64>,
    #[serde(default = "default_none")]
    pub term_start_entry_ref: Option<String>,
    #[serde(default = "default_none")]
    pub term_fencing_token: Option<u64>,
}

const fn default_none<T>() -> Option<T> {
    None
}

/// Serializable mirror of `molten_raft_core::model::RebuildCause`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PersistedRebuildCause {
    EmptyStart,
    Detected,
}

impl From<RebuildCause> for PersistedRebuildCause {
    fn from(value: RebuildCause) -> Self {
        match value {
            RebuildCause::EmptyStart => Self::EmptyStart,
            RebuildCause::Detected => Self::Detected,
        }
    }
}

impl From<PersistedRebuildCause> for RebuildCause {
    fn from(value: PersistedRebuildCause) -> Self {
        match value {
            PersistedRebuildCause::EmptyStart => Self::EmptyStart,
            PersistedRebuildCause::Detected => Self::Detected,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct StoredEntry {
    pub(super) index: u64,
    pub(super) term: u64,
    pub(super) request_ref: String,
    pub(super) command_ref: String,
    pub(super) command_schema_ref: String,
}

impl From<&ReplicatedEntry> for StoredEntry {
    fn from(entry: &ReplicatedEntry) -> Self {
        Self {
            index: entry.index,
            term: entry.term,
            request_ref: entry.request_ref.clone(),
            command_ref: entry.command_ref.clone(),
            command_schema_ref: entry.command_schema_ref.clone(),
        }
    }
}

impl From<StoredEntry> for ReplicatedEntry {
    fn from(entry: StoredEntry) -> Self {
        Self {
            index: entry.index,
            term: entry.term,
            request_ref: entry.request_ref,
            command_ref: entry.command_ref,
            command_schema_ref: entry.command_schema_ref,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct StoredSnapshot {
    pub(super) snapshot_ref: String,
    pub(super) group_binding_ref: String,
    pub(super) membership_ref: String,
    pub(super) config_epoch: u64,
    pub(super) fencing_epoch: u64,
    pub(super) last_included_index: u64,
    pub(super) last_included_term: u64,
    pub(super) application_state_ref: String,
    pub(super) completed_requests: BTreeMap<String, u64>,
}

impl From<&ReplicaSnapshot> for StoredSnapshot {
    fn from(snap: &ReplicaSnapshot) -> Self {
        Self {
            snapshot_ref: snap.snapshot_ref.clone(),
            group_binding_ref: snap.group_binding_ref.clone(),
            membership_ref: snap.membership_ref.clone(),
            config_epoch: snap.config_epoch,
            fencing_epoch: snap.fencing_epoch,
            last_included_index: snap.last_included_index,
            last_included_term: snap.last_included_term,
            application_state_ref: snap.application_state_ref.clone(),
            completed_requests: snap.completed_requests.clone(),
        }
    }
}

impl From<StoredSnapshot> for ReplicaSnapshot {
    fn from(snap: StoredSnapshot) -> Self {
        Self {
            snapshot_ref: snap.snapshot_ref,
            group_binding_ref: snap.group_binding_ref,
            membership_ref: snap.membership_ref,
            config_epoch: snap.config_epoch,
            fencing_epoch: snap.fencing_epoch,
            last_included_index: snap.last_included_index,
            last_included_term: snap.last_included_term,
            application_state_ref: snap.application_state_ref,
            completed_requests: snap.completed_requests,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct StoredGenesisSeedMeta {
    pub(super) snapshot_index: u64,
    pub(super) snapshot_term: u64,
    pub(super) application_state_ref: String,
}

/// Complete recovered state loaded from a `RedbRaftStore`.
#[derive(Clone, Debug)]
pub struct LoadedStoreState {
    pub hard_state: Option<PersistedHardState>,
    pub log: Vec<ReplicatedEntry>,
    pub payloads: BTreeMap<String, Vec<u8>>,
    pub snapshot: Option<(ReplicaSnapshot, Vec<u8>)>,
    pub genesis_seed: Option<GenesisSeedPayload>,
}

/// Recovered Raft metadata without eagerly materializing large snapshot/genesis blobs in RAM.
#[derive(Clone, Debug)]
pub struct LoadedStoreMetadata {
    pub hard_state: Option<PersistedHardState>,
    pub log: Vec<ReplicatedEntry>,
    pub payloads: BTreeMap<String, Vec<u8>>,
    pub snapshot: Option<ReplicaSnapshot>,
    pub has_genesis_seed: bool,
}

/// Optional verified snapshot write included in an atomic Raft step commit.
#[derive(Clone, Debug)]
pub struct AtomicSnapshotWrite<'a> {
    pub snapshot: &'a ReplicaSnapshot,
    pub bytes: &'a [u8],
    pub retain_suffix: bool,
}

/// Single-transaction group-commit batch for one Raft transition step.
///
/// Commits log truncations/appends (with BLAKE3-verified command payloads),
/// optional verified snapshot compaction, and updated hard-state/commit_index
/// in ONE single atomic Redb write transaction (1 fsync total), preserving the
/// W7 crash-safe ordering invariant and rejecting non-monotonic term regression.
#[derive(Clone, Debug)]
pub struct RaftStepBatch<'a> {
    pub truncate_from: Option<u64>,
    pub entries: &'a [ReplicatedEntry],
    pub payloads: &'a BTreeMap<String, Vec<u8>>,
    pub snapshot: Option<AtomicSnapshotWrite<'a>>,
    pub hard_state: Option<&'a PersistedHardState>,
}
