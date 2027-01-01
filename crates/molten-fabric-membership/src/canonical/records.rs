mod ops;
mod types;

pub use self::ops::*;
pub use self::types::*;
use super::*;

pub(super) const MEMBERSHIP_PROFILE_RECORD: &str = "fabric-membership-source-profile-v1";
pub(super) const MEMBERSHIP_VIEW_RECORD: &str = "fabric-membership-view-v1";
pub(super) const FAILURE_OBSERVATION_RECORD: &str = "fabric-failure-observation-set-v1";
pub(super) const PLACEMENT_OUTCOME_RECORD: &str = "fabric-placement-outcome-v1";
pub(super) const ASSIGNMENT_TRANSITION_RECORD: &str = "fabric-role-assignment-transition-v1";
pub(super) const MEMBERSHIP_STATUS_RECORD: &str = "fabric-membership-status-v1";
pub(super) const MEMBERSHIP_PORT_COUNT: usize = 4;
