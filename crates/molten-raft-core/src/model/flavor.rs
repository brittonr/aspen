//! Live Raft engine profile identities and static-vs-dynamic profile scoping.
//!
//! `live-raft-static-v1` (3 voters) and `live-raft-static-5-v1` (5 voters) bind static voter
//! counts. `live-raft-dynamic-v1` is a separate, default-denied dynamic profile implementing
//! Raft dissertation §4.1 single-server membership changes.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Profile identifier for the three-voter static live Raft profile.
// r[impl molten.consensus.live_raft_static_voter_counts]
pub const LIVE_RAFT_STATIC_3_PROFILE_ID: &str = "live-raft-static-v1";
/// Profile identifier for the five-voter static live Raft profile.
// r[impl molten.consensus.live_raft_static_voter_counts]
pub const LIVE_RAFT_STATIC_5_PROFILE_ID: &str = "live-raft-static-5-v1";
/// Profile identifier for the separate default-denied dynamic single-server (§4.1) Raft profile.
// r[impl molten.consensus.dynamic_membership_and_multiraft]
pub const LIVE_RAFT_DYNAMIC_PROFILE_ID: &str = "live-raft-dynamic-v1";
/// Production admission status for profiles outside the default engine registry
/// (`live-raft-static-5-v1` and `live-raft-dynamic-v1`).
// r[impl molten.consensus.live_raft_static_voter_counts]
// r[impl molten.consensus.dynamic_membership_and_multiraft]
pub const POLICY_GATED_DENIED_PRODUCTION_STATUS: &str = "policy-gated-denied-production";

/// The admitted live Raft engine profile bound to one consensus group.
// r[impl molten.consensus.live_raft_static_voter_counts]
// r[impl molten.consensus.dynamic_membership_and_multiraft]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum RaftEngineProfile {
    /// A static live Raft profile whose voter set is fixed to three or five voters.
    Static(super::StaticVoterCount),
    /// The separate default-denied dynamic single-server (§4.1) Raft profile
    /// (`live-raft-dynamic-v1`).
    Dynamic,
}

impl RaftEngineProfile {
    /// Every registered live Raft engine profile.
    pub const ALL: [Self; 3] = [
        Self::Static(super::StaticVoterCount::Three),
        Self::Static(super::StaticVoterCount::Five),
        Self::Dynamic,
    ];

    /// Resolve a canonical profile identifier; unregistered identifiers return `None`
    /// (fail-closed).
    pub fn from_profile_id(profile_id: &str) -> Option<Self> {
        match profile_id {
            LIVE_RAFT_STATIC_3_PROFILE_ID => Some(Self::Static(super::StaticVoterCount::Three)),
            LIVE_RAFT_STATIC_5_PROFILE_ID => Some(Self::Static(super::StaticVoterCount::Five)),
            LIVE_RAFT_DYNAMIC_PROFILE_ID => Some(Self::Dynamic),
            _ => None,
        }
    }

    /// Canonical wire and descriptor profile identifier.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Static(super::StaticVoterCount::Three) => LIVE_RAFT_STATIC_3_PROFILE_ID,
            Self::Static(super::StaticVoterCount::Five) => LIVE_RAFT_STATIC_5_PROFILE_ID,
            Self::Dynamic => LIVE_RAFT_DYNAMIC_PROFILE_ID,
        }
    }

    /// Whether this profile is one of the static voter-count profiles.
    pub const fn is_static(self) -> bool {
        matches!(self, Self::Static(_))
    }

    /// Whether this profile is the dynamic single-server (§4.1) profile.
    pub const fn is_dynamic(self) -> bool {
        matches!(self, Self::Dynamic)
    }

    /// The bound [`super::StaticVoterCount`] for static profiles, or `None` for
    /// `live-raft-dynamic-v1`.
    pub const fn static_voter_count(self) -> Option<super::StaticVoterCount> {
        match self {
            Self::Static(count) => Some(count),
            Self::Dynamic => None,
        }
    }

    /// Whether this profile appears in the default engine registry (`live-raft-static-v1` only).
    /// Both `live-raft-static-5-v1` and `live-raft-dynamic-v1` live outside the default engine
    /// registry with status `policy-gated-denied-production`.
    pub const fn is_in_default_engine_registry(self) -> bool {
        matches!(self, Self::Static(super::StaticVoterCount::Three))
    }

    /// Whether this profile is default-denied for production admission without explicit gating.
    pub const fn is_default_denied_production(self) -> bool {
        !self.is_in_default_engine_registry()
    }

    /// Whether `voting_members` is an admitted voting-cohort size for this profile.
    pub const fn admits_voting_count(self, voting_members: u32) -> bool {
        match self {
            Self::Static(count) => voting_members == count.voters(),
            Self::Dynamic => {
                voting_members >= crate::reconfig::ABSOLUTE_MIN_VOTERS
                    && voting_members <= crate::reconfig::MAX_DYNAMIC_VOTERS
            }
        }
    }

    /// Minimum effect bound per replica step for this profile and voting-cohort size.
    pub(crate) const fn minimum_step_effects(self, voting_members: u32) -> usize {
        match self {
            Self::Static(count) => count.minimum_step_effects(),
            Self::Dynamic => {
                let mut effects = crate::admission::MINIMUM_LIVE_REPLICA_STEP_EFFECTS;
                let mut extra_peers = voting_members.saturating_sub(super::StaticVoterCount::Three.voters());
                while extra_peers > 0 {
                    effects = effects.saturating_add(1);
                    extra_peers = extra_peers.saturating_sub(1);
                }
                effects
            }
        }
    }

    /// Deny any peer frame bound to a different engine profile (for example, static-3 vs static-5
    /// or static vs `live-raft-dynamic-v1`) as a substituted group binding.
    // r[impl molten.consensus.live_raft_static_voter_counts]
    // r[impl molten.consensus.dynamic_membership_and_multiraft]
    pub fn validate_peer_profile(self, peer_profile: Self) -> crate::denial::Result<()> {
        if self != peer_profile {
            return Err(crate::denial::ReplicaError::Denied("Raft message uses a substituted group binding"));
        }
        Ok(())
    }
}

impl core::fmt::Display for RaftEngineProfile {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.as_str())
    }
}
