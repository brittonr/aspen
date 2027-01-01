#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum FencingEnforcement {
    ProcessLocal,
    NodeLocalDurable,
    QuorumOrdered,
    ExternallyEnforced,
}

impl FencingEnforcement {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ProcessLocal => "process-local",
            Self::NodeLocalDurable => "node-local-durable",
            Self::QuorumOrdered => "quorum-ordered",
            Self::ExternallyEnforced => "externally-enforced",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FencingProfile {
    pub schema: String,
    pub profile_id: String,
    pub profile_ref: String,
    pub authority_ref: String,
    pub effect_port_ref: String,
    pub enforcement: FencingEnforcement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum AssignmentState {
    Proposed,
    Reserved,
    Assigned,
    Acknowledged,
    Active,
    Draining,
    Replacing,
    Released,
    Failed,
    Quarantined,
}

impl AssignmentState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Reserved => "reserved",
            Self::Assigned => "assigned",
            Self::Acknowledged => "acknowledged",
            Self::Active => "active",
            Self::Draining => "draining",
            Self::Replacing => "replacing",
            Self::Released => "released",
            Self::Failed => "failed",
            Self::Quarantined => "quarantined",
        }
    }

    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Released | Self::Quarantined)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignmentProposal {
    pub assignment_id: String,
    pub extension_id: String,
    pub service_id: String,
    pub role_id: String,
    pub role_kind: String,
    pub node_id: String,
    pub service_generation: u64,
    pub assignment_epoch: u64,
    pub fencing_token: u64,
    pub fencing_profile_ref: String,
    pub resource_reservation_ref: String,
    pub placement_plan_ref: String,
    pub authority_ref: String,
    pub durable_state_ref: Option<String>,
    pub predecessor_assignment_ref: Option<String>,
    pub predecessor_epoch: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleAssignment {
    pub schema: String,
    pub assignment_id: String,
    pub extension_id: String,
    pub service_id: String,
    pub role_id: String,
    pub role_kind: String,
    pub node_id: String,
    pub service_generation: u64,
    pub assignment_epoch: u64,
    pub fencing_token: u64,
    pub fencing_profile_ref: String,
    pub resource_reservation_ref: String,
    pub placement_plan_ref: String,
    pub authority_ref: String,
    pub durable_state_ref: Option<String>,
    pub predecessor_assignment_ref: Option<String>,
    pub predecessor_epoch: Option<u64>,
    pub state: AssignmentState,
    pub uncertain_old_owner: bool,
    pub transition_refs: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum AssignmentCommandKind {
    Reserve,
    Assign,
    Acknowledge,
    Activate,
    BeginDrain,
    BeginReplacement,
    Release,
    Fail,
    Quarantine,
}

impl AssignmentCommandKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Reserve => "reserve",
            Self::Assign => "assign",
            Self::Acknowledge => "acknowledge",
            Self::Activate => "activate",
            Self::BeginDrain => "begin-drain",
            Self::BeginReplacement => "begin-replacement",
            Self::Release => "release",
            Self::Fail => "fail",
            Self::Quarantine => "quarantine",
        }
    }

    /// Whether the command executes an external extension role-lifecycle effect.
    pub const fn has_role_effect(self) -> bool {
        !matches!(self, Self::Reserve | Self::Assign | Self::Acknowledge)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignmentCommand {
    pub kind: AssignmentCommandKind,
    pub assignment_id: String,
    pub service_generation: u64,
    pub assignment_epoch: u64,
    pub fencing_token: u64,
    pub transition_ref: String,
    pub uncertain_old_owner: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignmentTransition {
    pub previous_state: AssignmentState,
    pub next: RoleAssignment,
    pub kind: AssignmentCommandKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssignmentIssue {
    SchemaMismatch,
    EmptyField(&'static str),
    MalformedToken(&'static str),
    MalformedRef(&'static str),
    ZeroServiceGeneration,
    ZeroAssignmentEpoch,
    ZeroFencingToken,
    PredecessorFieldsIncomplete,
    SuccessorEpochNotAdvanced,
    AssignmentIdentityMismatch,
    RoleOwnershipMismatch,
    PredecessorAssignmentMismatch,
    StaleServiceGeneration {
        expected: u64,
        actual: u64,
    },
    StaleAssignmentEpoch {
        expected: u64,
        actual: u64,
    },
    StaleFencingToken {
        expected: u64,
        actual: u64,
    },
    InvalidTransition {
        state: AssignmentState,
        command: AssignmentCommandKind,
    },
    DuplicateTransitionRef,
    TransitionLimitExceeded,
    FencingProfileMismatch,
    FencingAuthorityMismatch,
    FencingStrengthInsufficient {
        available: FencingEnforcement,
        required: FencingEnforcement,
    },
    AssignmentNotActive(AssignmentState),
    AssignmentNotReleased(AssignmentState),
    AssignmentNotQuarantined(AssignmentState),
    QuarantineClearanceMismatch,
    QuarantineReconciliationMissing,
    QuarantineReconciliationMismatch,
    ResourceReservationMismatch,
    OperationScopeMismatch,
    DrainStateRequired,
    DrainDeadlineInvalid,
}
