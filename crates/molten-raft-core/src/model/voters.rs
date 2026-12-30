//! The static voter counts a live Raft profile admits, and the majority quorum each one needs.
//!
//! `live-raft-static-v1` binds three voters and `live-raft-static-5-v1` binds five. Membership
//! never changes inside one group: the count is fixed when the group binding is admitted, so the
//! transition function derives its quorum from the admitted voter set alone.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Voters of the three-voter profile (`live-raft-static-v1`).
pub const THREE_STATIC_VOTERS: usize = 3;
/// Voters of the five-voter profile (`live-raft-static-5-v1`).
pub const FIVE_STATIC_VOTERS: usize = 5;
/// The largest static voter count any live Raft profile admits.
pub const MAX_STATIC_VOTER_COUNT: usize = FIVE_STATIC_VOTERS;
/// Maximum number of non-voting learners tracked alongside a static odd-parity voting cohort.
pub const MAX_STATIC_LEARNERS: usize = 8;

/// Explicit Raft cluster membership role.
///
/// - [`Self::Voter`]: Full voting member; counts toward quorum, may initiate elections/lead, and
///   applies committed entries to the local state machine.
/// - [`Self::Learner`]: Non-voting catch-up / maintenance member; receives replicated log entries
///   and applies the state machine, but NEVER counts toward election or commit quorum and NEVER
///   initiates elections or grants votes.
/// - [`Self::Witness`]: Lightweight voting tiebreaker; counts toward odd-parity quorum, votes in
///   elections, and replicates log entries, but NEVER initiates elections and skips local
///   state-machine application (`applies_state_machine() == false`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MemberRole {
    Voter,
    Learner,
    Witness,
}

impl MemberRole {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Voter => "voter",
            Self::Learner => "learner",
            Self::Witness => "witness",
        }
    }

    /// Whether this role participates in election and commit quorum counts.
    pub const fn counts_for_quorum(self) -> bool {
        matches!(self, Self::Voter | Self::Witness)
    }

    /// Whether this role may initiate a pre-vote or election campaign to become leader.
    pub const fn may_initiate_election(self) -> bool {
        matches!(self, Self::Voter)
    }

    /// Whether this role applies committed log entries to a local application state machine.
    pub const fn applies_state_machine(self) -> bool {
        matches!(self, Self::Voter | Self::Learner)
    }

    /// Whether this role receives replicated Raft log entries from the leader.
    pub const fn receives_log_replication(self) -> bool {
        true
    }
}

/// One cluster member paired with its explicit [`MemberRole`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ClusterMember {
    pub node_id: String,
    pub role: MemberRole,
}

/// Leader-side replication progress tracked for a non-voting [`MemberRole::Learner`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LearnerProgress {
    pub next_index: u64,
    pub match_index: u64,
    pub caught_up: bool,
}

/// Role-aware cluster configuration preserving odd-parity [`StaticVoterCount`] quorum safety while
/// tracking non-voting [`MemberRole::Learner`] hosts and lightweight [`MemberRole::Witness`]
/// tiebreakers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterMemberConfig {
    pub membership_ref: String,
    pub config_epoch: u64,
    pub voters: Vec<String>,
    pub witnesses: Vec<String>,
    pub learners: Vec<String>,
}

impl ClusterMemberConfig {
    /// Validate odd-parity voting safety (`voters + witnesses` in `{3, 5}`, at least one full
    /// `Voter`, disjoint unique identifiers, and bounded `learners`) and return a canonically
    /// sorted configuration.
    pub fn validate(mut self, binding: &crate::admission::MembershipBinding<'_>) -> crate::denial::Result<Self> {
        crate::denial::refs::validate_labelled_content_ref(&self.membership_ref, "live Raft membership ref")?;
        if self.membership_ref != binding.membership_ref || self.config_epoch != binding.config_epoch {
            return Err(crate::denial::ReplicaError::Denied(
                "live Raft membership ref or configuration epoch is stale",
            ));
        }
        if self.voters.is_empty() {
            return Err(crate::denial::ReplicaError::Denied(
                "live Raft membership requires at least one full voter eligible to lead",
            ));
        }
        let voting_total = self
            .voters
            .len()
            .checked_add(self.witnesses.len())
            .ok_or(crate::denial::ReplicaError::Overflow("live Raft voting member count overflow"))?;
        if voting_total != binding.voter_count.voter_total() {
            return Err(crate::denial::ReplicaError::VoterCount {
                required: binding.voter_count.voter_total(),
            });
        }
        if self.learners.len() > MAX_STATIC_LEARNERS {
            return Err(crate::denial::ReplicaError::Denied("live Raft learner count exceeds static bound"));
        }

        let mut unique = alloc::collections::BTreeSet::new();
        for voter in &self.voters {
            crate::denial::refs::validate_identifier(voter, "live Raft voter id")?;
            if !unique.insert(voter.as_str()) {
                return Err(crate::denial::ReplicaError::Denied("live Raft membership contains a duplicate member"));
            }
        }
        for witness in &self.witnesses {
            crate::denial::refs::validate_identifier(witness, "live Raft witness id")?;
            if !unique.insert(witness.as_str()) {
                return Err(crate::denial::ReplicaError::Denied("live Raft membership contains a duplicate member"));
            }
        }
        for learner in &self.learners {
            crate::denial::refs::validate_identifier(learner, "live Raft learner id")?;
            if !unique.insert(learner.as_str()) {
                return Err(crate::denial::ReplicaError::Denied("live Raft membership contains a duplicate member"));
            }
        }
        self.voters.sort();
        self.witnesses.sort();
        self.learners.sort();
        Ok(self)
    }

    /// The strict-majority quorum derived strictly from voting members (`voters + witnesses`),
    /// never inflated by non-voting learners.
    pub fn quorum_count(&self) -> u32 {
        majority_quorum_u32(count_u32(&self.voters).saturating_add(count_u32(&self.witnesses)))
    }

    /// The admitted odd-parity [`StaticVoterCount`] of the voting cohort (`voters + witnesses`).
    pub fn voter_count(&self) -> Option<StaticVoterCount> {
        StaticVoterCount::of_members(self.voters.len().saturating_add(self.witnesses.len()))
    }

    /// All members that count toward quorum (`voters` + `witnesses`), sorted deterministically.
    pub fn voting_members(&self) -> Vec<String> {
        let mut combined = Vec::with_capacity(self.voters.len().saturating_add(self.witnesses.len()));
        combined.extend(self.voters.iter().cloned());
        combined.extend(self.witnesses.iter().cloned());
        combined.sort();
        combined
    }

    /// All replication targets for `leader_id` (voting peers plus non-voting learners).
    pub fn replication_targets(&self, leader_id: &str) -> Vec<String> {
        let mut targets = Vec::with_capacity(
            self.voters.len().saturating_add(self.witnesses.len()).saturating_add(self.learners.len()),
        );
        for member in self.voters.iter().chain(self.witnesses.iter()).chain(self.learners.iter()) {
            if member != leader_id {
                targets.push(member.clone());
            }
        }
        targets.sort();
        targets
    }

    /// Look up the [`MemberRole`] assigned to `node_id`.
    pub fn role_of(&self, node_id: &str) -> Option<MemberRole> {
        if self.voters.iter().any(|id| id == node_id) {
            Some(MemberRole::Voter)
        } else if self.witnesses.iter().any(|id| id == node_id) {
            Some(MemberRole::Witness)
        } else if self.learners.iter().any(|id| id == node_id) {
            Some(MemberRole::Learner)
        } else {
            None
        }
    }

    /// Project the voting cohort (`voters + witnesses`) into a [`StaticMembership`].
    pub fn to_static_membership(&self) -> StaticMembership {
        StaticMembership {
            membership_ref: self.membership_ref.clone(),
            config_epoch: self.config_epoch,
            voters: self.voting_members(),
        }
    }
}

/// Leader-side replication tracker for non-voting [`MemberRole::Learner`] nodes.
///
/// Tracks `next_index`, `match_index`, and catch-up status for offline/maintenance/onboarding
/// hosts without ever contributing learner acknowledgements to voter quorum calculation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LearnerReplicationTracker {
    pub progress: alloc::collections::BTreeMap<String, LearnerProgress>,
}

impl LearnerReplicationTracker {
    pub fn new_for_learners(learners: &[String], leader_next_index: u64) -> Self {
        let next_index = leader_next_index.max(INITIAL_LOG_INDEX);
        let progress = learners
            .iter()
            .take(MAX_STATIC_LEARNERS)
            .map(|learner| {
                (learner.clone(), LearnerProgress {
                    next_index,
                    match_index: INITIAL_COMMIT_INDEX,
                    caught_up: false,
                })
            })
            .collect::<alloc::collections::BTreeMap<_, _>>();
        Self { progress }
    }

    /// Record a successful `AppendEntriesResponse` from a non-voting learner.
    pub fn record_append_ack(&mut self, learner_id: &str, match_index: u64, leader_commit_index: u64) -> bool {
        let Some(entry) = self.progress.get_mut(learner_id) else {
            return false;
        };
        if match_index > entry.match_index {
            entry.match_index = match_index;
        }
        entry.next_index = entry.match_index.saturating_add(NEXT_LOG_INDEX_STEP);
        entry.caught_up = entry.match_index >= leader_commit_index;
        true
    }

    /// Backtrack `next_index` on a failed `AppendEntriesResponse` from a non-voting learner.
    pub fn record_append_conflict(&mut self, learner_id: &str, conflict_index: u64) -> bool {
        let Some(entry) = self.progress.get_mut(learner_id) else {
            return false;
        };
        let decremented = entry.next_index.saturating_sub(NEXT_LOG_INDEX_STEP).max(INITIAL_LOG_INDEX);
        entry.next_index = conflict_index.clamp(INITIAL_LOG_INDEX, decremented);
        entry.caught_up = false;
        true
    }

    pub fn is_caught_up(&self, learner_id: &str) -> bool {
        self.progress.get(learner_id).is_some_and(|entry| entry.caught_up)
    }

    pub fn caught_up_learners(&self) -> Vec<String> {
        self.progress.iter().filter(|(_, entry)| entry.caught_up).map(|(id, _)| id.clone()).collect()
    }
}

/// The static voter count one live Raft profile binds.
// r[impl molten.consensus.live_raft_static_voter_counts]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StaticVoterCount {
    /// Three voters (`live-raft-static-v1`); a quorum is two.
    Three,
    /// Five voters (`live-raft-static-5-v1`); a quorum is three.
    Five,
}

impl StaticVoterCount {
    /// Every admitted count, smallest first.
    pub const ALL: [Self; 2] = [Self::Three, Self::Five];

    /// The number of voters in the static membership.
    pub const fn voters(self) -> u32 {
        match self {
            Self::Three => 3,
            Self::Five => 5,
        }
    }

    /// The smallest voter set any two of which intersect: a strict majority.
    pub const fn quorum(self) -> u32 {
        self.voters() / 2 + 1
    }

    /// The admitted count with exactly `voters` members; any other size has none.
    pub fn from_voters(voters: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|count| count.voters() == voters)
    }

    /// The admitted count of a voter set of `members` voters.
    pub(crate) fn of_members(members: usize) -> Option<Self> {
        Self::ALL.into_iter().find(|count| count.voter_total() == members)
    }

    /// [`Self::voters`] as a collection length.
    pub(crate) const fn voter_total(self) -> usize {
        match self {
            Self::Three => THREE_STATIC_VOTERS,
            Self::Five => FIVE_STATIC_VOTERS,
        }
    }

    /// [`Self::quorum`] as a collection length.
    #[cfg(test)]
    pub(crate) const fn quorum_total(self) -> usize {
        majority_quorum(self.voter_total())
    }

    /// The fewest effects that hold one complete step of this group: the three-voter minimum, plus
    /// one peer send for every further voter.
    pub(crate) const fn minimum_step_effects(self) -> usize {
        crate::admission::MINIMUM_LIVE_REPLICA_STEP_EFFECTS + self.voter_total() - THREE_STATIC_VOTERS
    }
}

/// The strict-majority quorum of `voters` members.
pub(crate) const fn majority_quorum(voters: usize) -> usize {
    voters / 2 + 1
}

/// The strict-majority quorum of `voters` members as a fixed-width `u32`.
pub(crate) const fn majority_quorum_u32(voters: u32) -> u32 {
    voters / 2 + 1
}

/// Count elements of a small bounded collection as a fixed-width `u32` without integer casts.
pub(crate) fn count_u32<I>(items: I) -> u32
where I: IntoIterator {
    items.into_iter().fold(0u32, |acc, _| acc.saturating_add(1))
}

impl StaticMembership {
    /// The majority quorum of this admitted membership. Start admission and every step's state
    /// validation hold the voter set at an admitted [`StaticVoterCount`].
    pub(crate) fn quorum_count(&self) -> usize {
        majority_quorum(self.voters.len())
    }

    /// The admitted count of this membership's voter set, if it holds one.
    pub fn voter_count(&self) -> Option<StaticVoterCount> {
        StaticVoterCount::of_members(self.voters.len())
    }
}
