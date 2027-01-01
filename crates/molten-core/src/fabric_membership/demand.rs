use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardLabelConstraint {
    pub key: String,
    pub value: Option<String>,
    pub minimum_authority: LabelAuthority,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreferredLabel {
    pub key: String,
    pub value: String,
    pub minimum_authority: LabelAuthority,
    pub weight: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleRequirements {
    pub extension_id: String,
    pub service_id: String,
    pub role_kind: String,
    pub replica_count: u32,
    pub per_replica: ResourceAmount,
    pub required_features: Vec<String>,
    pub required_labels: Vec<HardLabelConstraint>,
    pub preferred_labels: Vec<PreferredLabel>,
    pub anti_affinity_label_keys: Vec<String>,
    pub distinct_nodes: bool,
    pub avoid_suspected: bool,
    pub allow_degraded: bool,
    pub policy_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapacityReservation {
    pub reservation_ref: String,
    pub node_id: String,
    pub resources: ResourceAmount,
    pub assignment_epoch: u64,
    pub released: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentRoleAssignment {
    pub assignment_ref: String,
    pub node_id: String,
    pub service_id: String,
    pub role_kind: String,
    pub assignment_epoch: u64,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacementRequest {
    pub requirements: RoleRequirements,
    pub current_assignments: Vec<CurrentRoleAssignment>,
    pub current_reservations: Vec<CapacityReservation>,
    pub failure_observations: Vec<FailureObservation>,
    pub detector_profiles: Vec<FailureDetectorProfile>,
    pub tie_break_order: Vec<String>,
    pub conflicting_view_refs: Vec<String>,
    pub now_ticks: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedRole {
    pub role_ordinal: u32,
    pub node_id: String,
    pub descriptor_ref: String,
    pub resources: ResourceAmount,
    pub preference_score: u64,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacementPlan {
    pub schema: String,
    pub view_id: String,
    pub view_epoch: u64,
    pub source_profile_ref: String,
    pub policy_ref: String,
    pub roles: Vec<PlannedRole>,
    pub residual_capacity: alloc::collections::BTreeMap<String, ResourceAmount>,
    pub degraded: bool,
    pub advisory_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum UnsatisfiedConstraintKind {
    ConflictingViews,
    InsufficientEligibleNodes,
    InsufficientCapacity,
    RequiredLabel,
    RequiredFeature,
    AntiAffinity,
    FailurePolicy,
    SearchLimit,
}

impl UnsatisfiedConstraintKind {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::ConflictingViews => "conflicting-views",
            Self::InsufficientEligibleNodes => "insufficient-eligible-nodes",
            Self::InsufficientCapacity => "insufficient-capacity",
            Self::RequiredLabel => "required-label",
            Self::RequiredFeature => "required-feature",
            Self::AntiAffinity => "anti-affinity",
            Self::FailurePolicy => "failure-policy",
            Self::SearchLimit => "search-limit",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsatisfiedConstraint {
    pub kind: UnsatisfiedConstraintKind,
    pub subject: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsatisfiedPlacement {
    pub view_id: String,
    pub policy_ref: String,
    pub constraints: Vec<UnsatisfiedConstraint>,
    pub partial_selection: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PlacementOutcome {
    Planned(PlacementPlan),
    Unsatisfied(UnsatisfiedPlacement),
}
