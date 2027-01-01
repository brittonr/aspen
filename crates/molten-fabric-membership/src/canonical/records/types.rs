use super::*;

pub const FABRIC_MEMBERSHIP_PORT_ID: &str = "molten.fabric.membership.views";
pub const FABRIC_FAILURE_OBSERVATION_PORT_ID: &str = "molten.fabric.membership.failure-observations";
pub const FABRIC_PLACEMENT_PORT_ID: &str = "molten.fabric.placement.plan";
pub const FABRIC_ASSIGNMENT_PORT_ID: &str = "molten.fabric.membership.assignments";
pub const FABRIC_MEMBERSHIP_PORT_VERSION: &str = "v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub profile: MembershipSourceProfile,
    pub admission_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub admitted: AdmittedMembershipView,
    pub view_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailureObservationSet {
    pub observations_ref: String,
    pub observations: std::collections::BTreeMap<String, ReducedFailureObservation>,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacementEnvelope {
    pub outcome_ref: String,
    pub outcome: PlacementOutcome,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignmentEnvelope {
    pub transition_ref: String,
    pub transition: AssignmentTransition,
    pub intent_ref: String,
    pub role_effect_ref: Option<String>,
    pub persistence_ref: String,
    pub value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusReadback {
    pub status_ref: String,
    pub view_ref: String,
    pub view_id: String,
    pub view_epoch: u64,
    pub provider_kind: MembershipProviderKind,
    pub member_ids: Vec<String>,
    pub active_assignments: u64,
    pub draining_assignments: u64,
    pub uncertain_assignments: u64,
    pub assignment_refs: Vec<String>,
    pub non_claims: Vec<MembershipNonClaim>,
    pub value: preserves::IOValue,
}
