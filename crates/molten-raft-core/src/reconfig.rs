//! Raft §4.1 dynamic single-server membership reconfiguration.
//!
//! Pure `#![no_std]` + `alloc` state machine enforcing the single-uncommitted-configuration-change
//! invariant, minimum safe voting-quorum floors, non-voting learner catch-up tracking, rollback of
//! truncated uncommitted configuration entries, and zero-downtime voter handoff (for example,
//! migrating a voter seat from a laptop `aspen3` to an always-on host `aspen2` via
//! `AddLearner(aspen2)` → `PromoteVoter(aspen2)` → `DemoteToLearner(aspen3)` without ever losing
//! quorum intersection).

mod error;
mod plan;
mod state;
mod types;
mod validate;

pub use error::ReconfigError;
pub use state::DynamicMembershipState;
pub use types::ABSOLUTE_MIN_VOTERS;
pub use types::ConfigChange;
pub use types::DEFAULT_MIN_SAFE_VOTERS;
pub use types::MAX_DYNAMIC_VOTERS;
pub use types::MembershipSnapshot;
pub use types::MembershipTransition;
pub use types::NodeId;
pub use types::PendingConfigChange;
