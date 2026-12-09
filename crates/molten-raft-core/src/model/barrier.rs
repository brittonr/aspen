//! The current-term no-op entry a new leader appends (Raft §5.4.2 and §8) as its commit barrier.
//!
//! A leader may count replicas only for entries of its own term, so until it commits one it cannot
//! tell which older entries are committed, and every linearizable read stays retryable. The no-op
//! gives it that entry at election instead of waiting for a client write. It is a log entry like
//! any other for replication, durability and identity, with fixed refs no client may use: it is
//! never applied as a command, never recorded as a completed request, and never answered as a
//! proposal outcome.

/// `blake3("molten.raft.leader-noop-command-schema.v1")`.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub const LEADER_NOOP_COMMAND_SCHEMA_REF: &str =
    "blake3:4983c136012f16952e826178267dfdfc9b7398c83fb7625151322210c920af12";
/// `blake3("molten.raft.leader-noop-request.v1")`.
pub const LEADER_NOOP_REQUEST_REF: &str = "blake3:720855a7bafed5727e53c2dcb53879f9dfea6622a35bf1dffa12772ab30886d1";
/// `blake3("molten.raft.leader-noop-command.v1")`.
pub const LEADER_NOOP_COMMAND_REF: &str = "blake3:99e4e385bf87c1dd2fa481c8763b843b086e188e43da2ceeaca95fce867bbbbc";

/// How a log entry relates to the reserved no-op refs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// A client command: it uses none of the reserved refs.
    Command,
    /// A leader no-op: it uses all three reserved refs.
    LeaderNoop,
    /// An entry that uses some, but not all, of the reserved refs.
    Malformed,
}

impl super::ReplicatedEntry {
    /// The no-op a leader appends at `index` when it wins `term`.
    pub fn leader_noop(index: u64, term: u64) -> Self {
        Self {
            index,
            term,
            request_ref: LEADER_NOOP_REQUEST_REF.into(),
            command_ref: LEADER_NOOP_COMMAND_REF.into(),
            command_schema_ref: LEADER_NOOP_COMMAND_SCHEMA_REF.into(),
        }
    }

    pub fn kind(&self) -> EntryKind {
        let reserved = [
            self.request_ref == LEADER_NOOP_REQUEST_REF,
            self.command_ref == LEADER_NOOP_COMMAND_REF,
            self.command_schema_ref == LEADER_NOOP_COMMAND_SCHEMA_REF,
        ];
        match reserved.iter().filter(|is_reserved| **is_reserved).count() {
            0 => EntryKind::Command,
            3 => EntryKind::LeaderNoop,
            _ => EntryKind::Malformed,
        }
    }

    /// Whether this is a leader no-op, which no consumer applies or answers as a command.
    pub fn is_leader_noop(&self) -> bool {
        self.kind() == EntryKind::LeaderNoop
    }
}

/// Whether a client proposal names a ref reserved for the leader no-op.
pub fn uses_reserved_noop_ref(request_ref: &str, command_ref: &str, command_schema_ref: &str) -> bool {
    request_ref == LEADER_NOOP_REQUEST_REF
        || command_ref == LEADER_NOOP_COMMAND_REF
        || command_schema_ref == LEADER_NOOP_COMMAND_SCHEMA_REF
}
