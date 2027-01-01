use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum SimulationFaultKind {
    Delay,
    Drop,
    Duplicate,
    Reorder,
    Partition,
    Reset,
    BoundedCorruption,
    CapacityExhaustion,
    Pause,
    Crash,
    Restart,
    ClockSkew,
    ClockJump,
    AuthorityRevocation,
    MembershipChange,
    PlacementReplacement,
    ConsistencyQuorumLoss,
}

impl SimulationFaultKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Delay => "delay",
            Self::Drop => "drop",
            Self::Duplicate => "duplicate",
            Self::Reorder => "reorder",
            Self::Partition => "partition",
            Self::Reset => "reset",
            Self::BoundedCorruption => "bounded-corruption",
            Self::CapacityExhaustion => "capacity-exhaustion",
            Self::Pause => "pause",
            Self::Crash => "crash",
            Self::Restart => "restart",
            Self::ClockSkew => "clock-skew",
            Self::ClockJump => "clock-jump",
            Self::AuthorityRevocation => "authority-revocation",
            Self::MembershipChange => "membership-change",
            Self::PlacementReplacement => "placement-replacement",
            Self::ConsistencyQuorumLoss => "consistency-quorum-loss",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationFaultAction {
    pub fault_id: String,
    pub kind: SimulationFaultKind,
    pub target: String,
    pub boundary: crate::fabric::FabricPortClass,
    pub activate_at_choice: u64,
    pub duration_choices: Option<u64>,
    pub resource_cost: u64,
    pub expected_observation: String,
    pub direct_extension_state_mutation: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum UniversalInvariantKind {
    NoAmbientEffect,
    NoStaleGenerationMutation,
    NoResourceBoundBypass,
    NoPortStateMachineViolation,
    ValidCanonicalRefs,
    CompleteTerminalCleanup,
}

impl UniversalInvariantKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoAmbientEffect => "no-ambient-effect",
            Self::NoStaleGenerationMutation => "no-stale-generation-mutation",
            Self::NoResourceBoundBypass => "no-resource-bound-bypass",
            Self::NoPortStateMachineViolation => "no-port-state-machine-violation",
            Self::ValidCanonicalRefs => "valid-canonical-refs",
            Self::CompleteTerminalCleanup => "complete-terminal-cleanup",
        }
    }
}

pub const REQUIRED_UNIVERSAL_INVARIANTS: [UniversalInvariantKind; REQUIRED_UNIVERSAL_INVARIANT_COUNT] = [
    UniversalInvariantKind::NoAmbientEffect,
    UniversalInvariantKind::NoStaleGenerationMutation,
    UniversalInvariantKind::NoResourceBoundBypass,
    UniversalInvariantKind::NoPortStateMachineViolation,
    UniversalInvariantKind::ValidCanonicalRefs,
    UniversalInvariantKind::CompleteTerminalCleanup,
];

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SimulationInvariant {
    Universal(UniversalInvariantKind),
    ExtensionSemantic {
        service: crate::fabric::ReferenceSystemKind,
        invariant_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationObservation {
    pub sequence: u64,
    pub node_id: String,
    pub service: Option<crate::fabric::ReferenceSystemKind>,
    pub generation: u64,
    pub state_ref: String,
    pub history_ref: String,
    pub port_event_ref: String,
    pub ambient_effect: bool,
    pub stale_generation_mutation: bool,
    pub resource_bound_bypass: bool,
    pub port_state_machine_violation: bool,
    pub terminal_cleanup_complete: bool,
    /// The canonical protocol projection of this step's admitted state.
    pub projection_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvariantResult {
    pub invariant: SimulationInvariant,
    pub passed: bool,
    pub first_failure_sequence: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationWorkloadStep {
    pub sequence: u64,
    pub node_id: String,
    pub request_ref: String,
    pub service: crate::fabric::ReferenceSystemKind,
    pub expected_failure_class: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationBounds {
    pub max_choices: u64,
    pub max_events: u64,
    pub max_virtual_ticks: u64,
    pub max_trace_bytes: u64,
    pub max_resource_units: u64,
    pub max_shrink_attempts: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulatedWorldManifest {
    pub schema: String,
    pub runtime_ref: String,
    pub scheduler_input_ref: String,
    pub entropy_input_ref: String,
    pub authority_ref: String,
    pub policy_ref: String,
    pub initial_durable_state_ref: String,
    pub resource_profile_ref: String,
    pub workload_ref: String,
    pub fault_plan_ref: String,
    pub invariant_set_ref: String,
    pub nodes: Vec<SimulatedNode>,
    pub port_profiles: Vec<SimulatedPortProfile>,
    pub workload: Vec<SimulationWorkloadStep>,
    pub faults: Vec<SimulationFaultAction>,
    pub invariants: Vec<SimulationInvariant>,
    pub bounds: SimulationBounds,
    pub claim_profile: SimulationClaimProfile,
    pub non_claims: Vec<SimulationNonClaim>,
    pub ambient_inputs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedSimulatedWorld {
    pub manifest: SimulatedWorldManifest,
    pub(crate) installed: Option<crate::fabric_simulation::AdmittedInstalledWorld>,
}

impl AdmittedSimulatedWorld {
    pub fn installed(&self) -> Option<&crate::fabric_simulation::AdmittedInstalledWorld> {
        self.installed.as_ref()
    }
}
