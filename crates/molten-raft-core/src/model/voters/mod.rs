//! The static voter counts a live Raft profile admits, and the majority quorum each one needs.
//!
//! `live-raft-static-v1` binds three voters and `live-raft-static-5-v1` binds five. Membership
//! never changes inside one group: the count is fixed when the group binding is admitted, so the
//! transition function derives its quorum from the admitted voter set alone.

mod roster;

pub use roster::*;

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

/// The static voter count one live Raft profile binds.
// r[impl molten.consensus.live_raft_static_voter_counts]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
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
        (self.voters() / 2).saturating_add(1)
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
        (usize::saturating_add(crate::admission::MINIMUM_LIVE_REPLICA_STEP_EFFECTS, self.voter_total()))
            .saturating_sub(THREE_STATIC_VOTERS)
    }
}

/// The strict-majority quorum of `voters` members.
pub(crate) const fn majority_quorum(voters: usize) -> usize {
    (voters / 2).saturating_add(1)
}

/// The strict-majority quorum of `voters` members as a fixed-width `u32`.
pub(crate) const fn majority_quorum_u32(voters: u32) -> u32 {
    (voters / 2).saturating_add(1)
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
