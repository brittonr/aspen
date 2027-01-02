//! Config-bound quorum rounds for `live-raft-dynamic-v1`.
//!
//! Every in-flight `PreVote`, `RequestVote`, `AppendEntries` commit, and `ReadProbe` round binds
//! the `(config_epoch, config_ref)` active when opened. Whenever a configuration entry is
//! appended, truncated, or replaced by a snapshot, all rounds bound to the superseded
//! configuration are cancelled immediately so zero stale quorum credit survives.
// r[impl molten.consensus.dynamic_membership_and_multiraft]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Static bound on simultaneously tracked config-bound quorum rounds.
pub const MAX_TRACKED_QUORUM_ROUNDS: usize = 256;

/// Protocol class of a config-bound quorum round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum QuorumRoundKind {
    PreVote,
    RequestVote,
    AppendCommit,
    ReadProbe,
}

impl QuorumRoundKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PreVote => "pre-vote",
            Self::RequestVote => "request-vote",
            Self::AppendCommit => "append-commit",
            Self::ReadProbe => "read-probe",
        }
    }
}

/// Deterministic lookup key for an open quorum round.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct QuorumRoundKey {
    pub kind: QuorumRoundKind,
    pub round_id: String,
}

/// One in-flight quorum round bound to a specific `(config_epoch, config_ref)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuorumRound {
    pub kind: QuorumRoundKind,
    pub round_id: String,
    pub term: u64,
    pub config_epoch: u64,
    pub config_ref: String,
    pub grants: alloc::collections::BTreeSet<super::types::NodeId>,
}

/// Tracks all in-flight config-bound quorum rounds and cancels stale rounds whenever active
/// membership changes (via append, conflict truncation, or snapshot installation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuorumRoundTracker {
    active_config_epoch: u64,
    active_config_ref: String,
    rounds: alloc::collections::BTreeMap<QuorumRoundKey, QuorumRound>,
}

/// One peer grant arriving for a config-bound quorum round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuorumGrant<'a> {
    pub kind: QuorumRoundKind,
    pub round_id: &'a str,
    pub voter_id: &'a str,
    pub term: u64,
    pub config_epoch: u64,
    pub config_ref: &'a str,
}

impl QuorumRoundTracker {
    pub fn new(active_config_epoch: u64, active_config_ref: String) -> Self {
        Self {
            active_config_epoch,
            active_config_ref,
            rounds: alloc::collections::BTreeMap::new(),
        }
    }

    pub const fn active_config_epoch(&self) -> u64 {
        self.active_config_epoch
    }

    pub fn active_config_ref(&self) -> &str {
        &self.active_config_ref
    }

    pub fn open_round_count(&self) -> u32 {
        crate::model::count_u32(self.rounds.keys())
    }

    pub fn get(&self, kind: QuorumRoundKind, round_id: &str) -> Option<&QuorumRound> {
        let key = QuorumRoundKey {
            kind,
            round_id: round_id.to_owned(),
        };
        self.rounds.get(&key)
    }

    /// Open (or restart) a quorum round bound to the currently active `(config_epoch, config_ref)`.
    /// Returns `false` if the static round bound would be exceeded.
    pub fn open_round(
        &mut self,
        kind: QuorumRoundKind,
        round_id: String,
        term: u64,
        initial_grants: impl IntoIterator<Item = super::types::NodeId>,
    ) -> bool {
        let key = QuorumRoundKey {
            kind,
            round_id: round_id.clone(),
        };
        if !self.rounds.contains_key(&key) && self.rounds.len() >= MAX_TRACKED_QUORUM_ROUNDS {
            return false;
        }
        let round = QuorumRound {
            kind,
            round_id,
            term,
            config_epoch: self.active_config_epoch,
            config_ref: self.active_config_ref.clone(),
            grants: initial_grants.into_iter().collect(),
        };
        self.rounds.insert(key, round);
        true
    }

    /// Record a grant carrying `(term, config_epoch, config_ref)` against `active_config`.
    ///
    /// Returns `true` ONLY when the round exists, matches the active `(config_epoch, config_ref)`
    /// and `term`, the grant's `(config_epoch, config_ref)` matches the active config, `voter_id`
    /// is an active voting member, AND the distinct grants now reach
    /// `active_config.quorum_count()`. Stale or mismatched grants add zero credit and return
    /// `false`.
    pub fn record_grant(&mut self, grant: &QuorumGrant<'_>, active_config: &super::types::MembershipConfig) -> bool {
        let has_grant_mismatch =
            grant.config_epoch != self.active_config_epoch || grant.config_ref != self.active_config_ref;
        let has_active_mismatch = active_config.config_epoch != self.active_config_epoch
            || active_config.config_ref != self.active_config_ref;
        if has_grant_mismatch || has_active_mismatch {
            return false;
        }
        if !active_config.voting_members().contains(grant.voter_id) {
            return false;
        }
        let key = QuorumRoundKey {
            kind: grant.kind,
            round_id: grant.round_id.to_owned(),
        };
        let Some(round) = self.rounds.get_mut(&key) else {
            return false;
        };
        if round.term != grant.term
            || round.config_epoch != self.active_config_epoch
            || round.config_ref != self.active_config_ref
        {
            return false;
        }
        round.grants.insert(grant.voter_id.to_owned());
        debug_assert_eq!(round.config_epoch, self.active_config_epoch);
        debug_assert!(round.grants.contains(grant.voter_id));
        crate::model::count_u32(&round.grants) >= active_config.quorum_count()
    }

    /// Close and remove a specific open round (for example, once a read or election completes).
    pub fn close_round(&mut self, kind: QuorumRoundKind, round_id: &str) -> Option<QuorumRound> {
        let key = QuorumRoundKey {
            kind,
            round_id: round_id.to_owned(),
        };
        self.rounds.remove(&key)
    }

    /// Cancel all rounds of a specific [`QuorumRoundKind`].
    pub fn cancel_kind(&mut self, kind: QuorumRoundKind) -> Vec<QuorumRound> {
        let keys: Vec<QuorumRoundKey> = self.rounds.keys().filter(|key| key.kind == kind).cloned().collect();
        let mut cancelled = Vec::with_capacity(keys.len());
        for key in keys {
            if let Some(round) = self.rounds.remove(&key) {
                cancelled.push(round);
            }
        }
        cancelled
    }

    /// Update the active configuration binding after a config append, log conflict truncation, or
    /// snapshot install. Cancels and returns every in-flight round bound to a superseded
    /// `(config_epoch, config_ref)` so zero stale quorum credit survives across configurations.
    pub fn on_config_changed(&mut self, new_config_epoch: u64, new_config_ref: String) -> Vec<QuorumRound> {
        let is_changed = self.active_config_epoch != new_config_epoch || self.active_config_ref != new_config_ref;
        self.active_config_epoch = new_config_epoch;
        self.active_config_ref = new_config_ref;
        if !is_changed {
            return Vec::new();
        }
        let cancelled: Vec<QuorumRound> = self.rounds.values().cloned().collect();
        self.rounds.clear();
        cancelled
    }
}
