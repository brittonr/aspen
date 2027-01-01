#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod hazard;
mod trace;

pub use hazard::*;
pub use trace::*;

mod schemas {
    pub const FABRIC_SIMULATION_WORLD_SCHEMA: &str = "molten.fabric-simulation.world.v1";
    pub const FABRIC_SIMULATION_RUN_SCHEMA: &str = "molten.fabric-simulation.run.v1";
    pub const FABRIC_SIMULATION_REPRO_SCHEMA: &str = "molten.fabric-simulation.repro.v1";
    pub const FABRIC_SIMULATION_PROFILE_ID: &str = "deterministic-whole-system-v1";
    pub const FABRIC_SIMULATION_PORT_VERSION: &str = "v1";
    pub const MAX_WORLD_NODES: usize = 64;
    pub const MAX_WORLD_PORT_PROFILES: usize = 32;
    pub const MAX_WORLD_WORKLOAD_STEPS: usize = 4_096;
    pub const MAX_WORLD_FAULTS: usize = 1_024;
    pub const MAX_WORLD_INVARIANTS: usize = 128;
    pub const MAX_WORLD_NON_CLAIMS: usize = 16;
    pub const MAX_WORLD_REF_ITEMS: usize = 256;
}
mod limits {
    pub const MAX_WORLD_IDENTIFIER_BYTES: usize = 256;
    pub const MAX_ELIGIBLE_CHOICES: usize = 4_096;
    pub const MAX_SHRINK_ATTEMPTS: u64 = 4_096;
    pub const FIRST_CHOICE_POSITION: u64 = 0;
    pub const FIRST_EVENT_POSITION: u64 = 0;
    pub const FIRST_VIRTUAL_TICK: u64 = 0;
    pub const FIRST_WORKLOAD_SEQUENCE: u64 = 0;
    pub const INITIAL_EXTENSION_GENERATION: u64 = 1;
    pub const UNIT_RESOURCE_COST: u64 = 1;
}
mod contracts {
    pub const REQUIRED_SIMULATION_PORT_CLASS_COUNT: usize = 13;
    pub const REQUIRED_UNIVERSAL_INVARIANT_COUNT: usize = 6;
    pub const REQUIRED_SIMULATION_NON_CLAIM_COUNT: usize = 7;
    pub const PENDING_SEMANTIC_OUTPUT_REF: &str = "pending-semantic-output";
    pub const REQUIRED_SIMULATION_PORT_CLASSES: [crate::fabric::FabricPortClass; REQUIRED_SIMULATION_PORT_CLASS_COUNT] = [
        crate::fabric::FabricPortClass::Authority,
        crate::fabric::FabricPortClass::Transport,
        crate::fabric::FabricPortClass::DurableState,
        crate::fabric::FabricPortClass::Time,
        crate::fabric::FabricPortClass::Scheduling,
        crate::fabric::FabricPortClass::Membership,
        crate::fabric::FabricPortClass::Placement,
        crate::fabric::FabricPortClass::Consistency,
        crate::fabric::FabricPortClass::Supervision,
        crate::fabric::FabricPortClass::Policy,
        crate::fabric::FabricPortClass::Resources,
        crate::fabric::FabricPortClass::Simulation,
        crate::fabric::FabricPortClass::Evidence,
    ];
}

mod claims {
    use super::*;
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum SimulationClaimProfile {
        PureModel,
        DeterministicWholeSystem,
        MultiProcessLive,
        HostChaos,
        VmHardware,
    }

    impl SimulationClaimProfile {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::PureModel => "pure-model",
                Self::DeterministicWholeSystem => "deterministic-whole-system",
                Self::MultiProcessLive => "multi-process-live",
                Self::HostChaos => "host-chaos",
                Self::VmHardware => "vm-hardware",
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum SimulationNonClaim {
        LiveTransport,
        LiveDisk,
        OperatingSystemTiming,
        ProductionScale,
        ProductionReadiness,
        ExternalProductCompatibility,
        ArbitraryScheduleCorrectness,
    }

    impl SimulationNonClaim {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::LiveTransport => "does-not-prove-live-transport",
                Self::LiveDisk => "does-not-prove-live-disk",
                Self::OperatingSystemTiming => "does-not-prove-operating-system-timing",
                Self::ProductionScale => "does-not-prove-production-scale",
                Self::ProductionReadiness => "does-not-prove-production-readiness",
                Self::ExternalProductCompatibility => "does-not-prove-external-product-compatibility",
                Self::ArbitraryScheduleCorrectness => "does-not-prove-arbitrary-schedule-correctness",
            }
        }
    }

    pub const REQUIRED_SIMULATION_NON_CLAIMS: [SimulationNonClaim; REQUIRED_SIMULATION_NON_CLAIM_COUNT] = [
        SimulationNonClaim::LiveTransport,
        SimulationNonClaim::LiveDisk,
        SimulationNonClaim::OperatingSystemTiming,
        SimulationNonClaim::ProductionScale,
        SimulationNonClaim::ProductionReadiness,
        SimulationNonClaim::ExternalProductCompatibility,
        SimulationNonClaim::ArbitraryScheduleCorrectness,
    ];
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionEngineIdentity {
    pub implementation_ref: String,
    pub manifest_ref: String,
    pub callback_dispatcher_ref: String,
    pub protocol_core_ref: String,
    pub state_machine_ref: String,
    pub schema_set_ref: String,
    pub port_contract_set_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SameEngineWitness {
    pub simulation: ExtensionEngineIdentity,
    pub live: ExtensionEngineIdentity,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulatedNode {
    pub node_id: String,
    pub extension_id: String,
    pub service_id: String,
    pub generation: u64,
    pub initial_state_ref: String,
    pub membership_view_ref: String,
    pub placement_ref: String,
    pub consistency_profile_ref: String,
    pub same_core: SameEngineWitness,
    pub required_port_classes: Vec<crate::fabric::FabricPortClass>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulatedPortProfile {
    pub class: crate::fabric::FabricPortClass,
    pub port_id: String,
    pub version: String,
    pub implementation_profile: String,
    pub descriptor_ref: String,
    pub command_schema_ref: String,
    pub event_schema_ref: String,
    pub deterministic: bool,
    pub declared_faults: Vec<SimulationFaultKind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimEvidence {
    pub profile: SimulationClaimProfile,
    pub implementation_ref: String,
    pub environment_ref: Option<String>,
    pub adapter_refs: Vec<String>,
    pub lifecycle_ref: Option<String>,
    pub fault_ref: Option<String>,
    pub operator_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaimPromotionDecision {
    pub admitted: bool,
    pub target: SimulationClaimProfile,
    pub missing_evidence: Vec<&'static str>,
}

pub use claims::*;
pub use contracts::*;
pub use limits::*;
pub use schemas::*;
