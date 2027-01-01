//! A member rebuilding because it has no durable Raft state it can vouch for: it started over an
//! empty Raft namespace (a replaced disk, or a fresh cohort's first start), or a leader showed that
//! it lost an entry it acknowledged.
//!
//! The rebuilding member grants no vote or pre-vote and starts no election until it is admitted.
//! It first learns a term floor from every other voter (`Floor`). When every report shows an empty
//! log it is admitted at once; otherwise it moves above the floor to a fence term and follows
//! leaders of that term or later (`Fenced`), and is a voter again once its commit index covers an
//! entry of a term at or above the fence. See `transition::diskloss`.

/// Why a member is rebuilding; persisted with the durable rebuild marker.
// r[impl molten.consensus.disk_loss_rebuild_entry]
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RebuildCause {
    /// The member started over a Raft namespace holding no durable state.
    EmptyStart,
    /// A leader reported an acknowledgement the member's own log no longer holds.
    Detected,
}

impl RebuildCause {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EmptyStart => "empty-start",
            Self::Detected => "detected",
        }
    }

    /// The cause a durable marker names, if it names one.
    pub fn from_name(name: &str) -> Option<Self> {
        [Self::EmptyStart, Self::Detected].into_iter().find(|cause| cause.as_str() == name)
    }
}

/// The rebuild of one member: why it started, the round its queries carry, and its phase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rebuild {
    pub cause: RebuildCause,
    /// Unique to this rebuild's process start; reports under any other round are ignored.
    pub round_ref: String,
    pub phase: RebuildPhase,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RebuildPhase {
    /// Collecting one post-loss report from every other voter.
    Floor {
        /// Reporter to its highest reported term.
        reports: alloc::collections::BTreeMap<String, u64>,
        /// Whether any report showed a log entry or snapshot.
        has_peer_entries: bool,
    },
    /// Above every term the lost incarnation acted in; following leaders of `fence_term` or later.
    Fenced { fence_term: u64 },
}

impl Rebuild {
    /// A rebuild entering its floor phase.
    pub const fn starting(cause: RebuildCause, round_ref: String) -> Self {
        Self {
            cause,
            round_ref,
            phase: RebuildPhase::Floor {
                reports: alloc::collections::BTreeMap::new(),
                has_peer_entries: false,
            },
        }
    }

    /// The fence term, once the floor is known.
    pub const fn fence_term(&self) -> Option<u64> {
        match self.phase {
            RebuildPhase::Floor { .. } => None,
            RebuildPhase::Fenced { fence_term } => Some(fence_term),
        }
    }
}
