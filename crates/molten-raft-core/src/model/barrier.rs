//! Reserved system log entries: the current-term leader no-op (Raft §5.4.2 and §8) and
//! single-server dynamic membership configuration entries (Raft §4.1).
//!
//! A leader may count replicas only for entries of its own term, so until it commits one it cannot
//! tell which older entries are committed, and every linearizable read and membership change stays
//! blocked. The no-op gives it that entry at election instead of waiting for a client write.
//! Configuration entries bind a reserved schema ref and carry the canonical `config_ref` in
//! `command_ref` so neither no-ops nor config entries can ever be forged by client proposals.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// `blake3("molten.raft.leader-noop-command-schema.v1")`.
pub const LEADER_NOOP_COMMAND_SCHEMA_REF: &str =
    "blake3:4983c136012f16952e826178267dfdfc9b7398c83fb7625151322210c920af12";
/// `blake3("molten.raft.leader-noop-request.v1")`.
pub const LEADER_NOOP_REQUEST_REF: &str = "blake3:720855a7bafed5727e53c2dcb53879f9dfea6622a35bf1dffa12772ab30886d1";
/// `blake3("molten.raft.leader-noop-command.v1")`.
pub const LEADER_NOOP_COMMAND_REF: &str = "blake3:99e4e385bf87c1dd2fa481c8763b843b086e188e43da2ceeaca95fce867bbbbc";
/// `blake3("molten.raft.config-change-command-schema.v1")`.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
pub const CONFIG_CHANGE_COMMAND_SCHEMA_REF: &str =
    "blake3:f102b64d25eea5089b8fdcb17dbbba7500fa4462794dde15a419cabdc5a553e6";

/// How a log entry relates to reserved system refs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// A client command: it uses none of the reserved refs.
    Command,
    /// A leader no-op: it uses all three reserved no-op refs.
    LeaderNoop,
    /// A Raft §4.1 single-server membership configuration entry carrying `config_ref` in
    /// `command_ref` and [`CONFIG_CHANGE_COMMAND_SCHEMA_REF`] in `command_schema_ref`.
    ConfigChange,
    /// An entry that mixes reserved refs inconsistently.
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

    /// A dynamic §4.1 membership configuration log entry at `(index, term)` binding `config_ref`.
    // r[impl molten.consensus.dynamic_membership_and_multiraft]
    pub fn config_change(index: u64, term: u64, request_ref: String, config_ref: String) -> Self {
        Self {
            index,
            term,
            request_ref,
            command_ref: config_ref,
            command_schema_ref: CONFIG_CHANGE_COMMAND_SCHEMA_REF.into(),
        }
    }

    pub fn kind(&self) -> EntryKind {
        let noop_reserved = [
            self.request_ref == LEADER_NOOP_REQUEST_REF,
            self.command_ref == LEADER_NOOP_COMMAND_REF,
            self.command_schema_ref == LEADER_NOOP_COMMAND_SCHEMA_REF,
        ];
        let noop_count = noop_reserved.iter().filter(|is_reserved| **is_reserved).count();
        let is_config_schema = self.command_schema_ref == CONFIG_CHANGE_COMMAND_SCHEMA_REF;
        let has_config_schema_elsewhere = self.request_ref == CONFIG_CHANGE_COMMAND_SCHEMA_REF
            || self.command_ref == CONFIG_CHANGE_COMMAND_SCHEMA_REF;

        if has_config_schema_elsewhere {
            return EntryKind::Malformed;
        }
        if is_config_schema {
            return if noop_count == 0 {
                EntryKind::ConfigChange
            } else {
                EntryKind::Malformed
            };
        }
        match noop_count {
            0 => EntryKind::Command,
            3 => EntryKind::LeaderNoop,
            _ => EntryKind::Malformed,
        }
    }

    /// Whether this is a leader no-op, which no consumer applies or answers as a command.
    pub fn is_leader_noop(&self) -> bool {
        self.kind() == EntryKind::LeaderNoop
    }

    /// Whether this is a dynamic membership configuration entry.
    pub fn is_config_change(&self) -> bool {
        self.kind() == EntryKind::ConfigChange
    }
}

/// Whether a client proposal names a ref reserved for the leader no-op or dynamic configuration.
pub fn uses_reserved_noop_ref(request_ref: &str, command_ref: &str, command_schema_ref: &str) -> bool {
    request_ref == LEADER_NOOP_REQUEST_REF
        || command_ref == LEADER_NOOP_COMMAND_REF
        || command_schema_ref == LEADER_NOOP_COMMAND_SCHEMA_REF
        || request_ref == CONFIG_CHANGE_COMMAND_SCHEMA_REF
        || command_ref == CONFIG_CHANGE_COMMAND_SCHEMA_REF
        || command_schema_ref == CONFIG_CHANGE_COMMAND_SCHEMA_REF
}
