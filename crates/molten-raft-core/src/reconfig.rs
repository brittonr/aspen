//! Raft §4.1 dynamic single-server membership reconfiguration (`live-raft-dynamic-v1`).
//!
//! Pure `#![no_std]` + `alloc` state machine enforcing:
//! - Current-term commit barrier before proposing membership changes,
//! - At-most-one uncommitted configuration entry in flight,
//! - Durable canonical `(config_epoch, config_ref)` per configuration entry,
//! - Config-bound quorum rounds (`PreVote`, `RequestVote`, `AppendCommit`, `ReadProbe`) cancelling
//!   on config append, truncation, or snapshot install,
//! - Deterministic snapshot-boundary + retained-log-suffix membership reconstruction,
//! - Exact `recover-single-member-disk-loss` `C_auth` advancement with proven committed removal.
// r[impl molten.consensus.dynamic_membership_and_multiraft]

#[path = "reconfig/validate.rs"]
mod checks;
#[path = "reconfig/error.rs"]
mod fault;
#[path = "reconfig/replay/logops.rs"]
mod logops;
#[path = "reconfig/state/mod.rs"]
mod machine;
#[path = "reconfig/plan.rs"]
mod plan;
#[path = "reconfig/replay/rebuild.rs"]
mod rebuild;
#[path = "reconfig/replay/reconstruct.rs"]
mod replay;
#[path = "reconfig/rounds.rs"]
mod rounds;
#[path = "reconfig/types.rs"]
mod types;

pub use fault::ReconfigError;
pub use logops::SnapshotSuffixPolicy;
pub use machine::DynamicMembershipState;
pub use machine::LearnerCatchUpPolicy;
pub use machine::ProposeConfigRequest;
pub use rebuild::CommittedRemovalAttestation;
pub use rebuild::CommittedRemovalProof;
pub use rebuild::RemovalProofContext;
pub use rebuild::verify_committed_removal;
pub use replay::ReconstructedMembership;
pub use replay::config_at_index;
pub use replay::reconstruct_from_snapshot_and_suffix;
pub use rounds::MAX_TRACKED_QUORUM_ROUNDS;
pub use rounds::QuorumGrant;
pub use rounds::QuorumRound;
pub use rounds::QuorumRoundKey;
pub use rounds::QuorumRoundKind;
pub use rounds::QuorumRoundTracker;
pub use types::ABSOLUTE_MIN_VOTERS;
pub use types::ConfigChange;
pub use types::ConfigLogEntry;
pub use types::DEFAULT_MIN_SAFE_VOTERS;
pub use types::INITIAL_DYNAMIC_CONFIG_REF;
pub use types::MAX_DYNAMIC_VOTERS;
pub use types::MembershipConfig;
pub use types::MembershipConfigIdentity;
pub use types::MembershipSnapshot;
pub use types::MembershipTransition;
pub use types::NodeId;
pub use types::PendingConfigChange;
pub use types::SnapshotConfigBoundary;
