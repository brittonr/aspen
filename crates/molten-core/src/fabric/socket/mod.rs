#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod checks;
#[path = "continuity.rs"]
mod handoff;
#[cfg(test)]
mod tests;

pub use checks::*;
pub use handoff::*;

mod kinds {
    pub const FABRIC_PORT_DESCRIPTOR_SCHEMA: &str = "molten.fabric.port-descriptor.v1";
    pub const FABRIC_PORT_REGISTRY_SCHEMA: &str = "molten.fabric.port-registry.v1";
    pub const FABRIC_PORT_BINDING_SCHEMA: &str = "molten.fabric.port-binding.v1";

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum FabricPortClass {
        Authority,
        Transport,
        DurableState,
        Execution,
        Time,
        Scheduling,
        Membership,
        Placement,
        Consistency,
        Supervision,
        Policy,
        Resources,
        Simulation,
        Evidence,
    }

    impl FabricPortClass {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Authority => "authority",
                Self::Transport => "transport",
                Self::DurableState => "durable-state",
                Self::Execution => "execution",
                Self::Time => "time",
                Self::Scheduling => "scheduling",
                Self::Membership => "membership",
                Self::Placement => "placement",
                Self::Consistency => "consistency",
                Self::Supervision => "supervision",
                Self::Policy => "policy",
                Self::Resources => "resources",
                Self::Simulation => "simulation",
                Self::Evidence => "evidence",
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum DeterminismClass {
        Pure,
        DeterministicWithRecordedInputs,
        ExternalEffect,
    }

    impl DeterminismClass {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Pure => "pure",
                Self::DeterministicWithRecordedInputs => "deterministic-with-recorded-inputs",
                Self::ExternalEffect => "external-effect",
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum ReplayClass {
        Recompute,
        RecordedEffectRequired,
        EvidenceOnly,
        NotReplayable,
    }

    impl ReplayClass {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Recompute => "recompute",
                Self::RecordedEffectRequired => "recorded-effect-required",
                Self::EvidenceOnly => "evidence-only",
                Self::NotReplayable => "not-replayable",
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum FabricResource {
        Memory,
        StorageBytes,
        NetworkBytes,
        ExecutionMillis,
        InputBytes,
        OutputBytes,
        Concurrency,
        QueueDepth,
        LogicalTime,
        Diagnostics,
    }

    impl FabricResource {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Memory => "memory",
                Self::StorageBytes => "storage-bytes",
                Self::NetworkBytes => "network-bytes",
                Self::ExecutionMillis => "execution-millis",
                Self::InputBytes => "input-bytes",
                Self::OutputBytes => "output-bytes",
                Self::Concurrency => "concurrency",
                Self::QueueDepth => "queue-depth",
                Self::LogicalTime => "logical-time",
                Self::Diagnostics => "diagnostics",
            }
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FabricPortKey {
    pub port_id: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FabricPortDescriptor {
    pub schema: String,
    pub port_id: String,
    pub version: String,
    pub class: FabricPortClass,
    pub operation_classes: Vec<String>,
    pub input_schema_refs: Vec<String>,
    pub output_schema_refs: Vec<String>,
    pub authority_requirements: Vec<super::FabricAuthority>,
    pub resource_requirements: Vec<FabricResource>,
    pub determinism: DeterminismClass,
    pub replay: ReplayClass,
    pub implementation_profile: String,
    pub conformance_refs: Vec<String>,
    pub non_claims: Vec<super::FabricNonClaim>,
    pub enabled: bool,
}

impl FabricPortDescriptor {
    pub fn key(&self) -> FabricPortKey {
        FabricPortKey {
            port_id: self.port_id.clone(),
            version: self.version.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FabricPortRequirement {
    pub port_id: String,
    pub version: String,
    pub class: FabricPortClass,
    pub operation_classes: Vec<String>,
    pub input_schema_refs: Vec<String>,
    pub output_schema_refs: Vec<String>,
    pub allowed_authorities: Vec<super::FabricAuthority>,
    pub available_resources: Vec<FabricResource>,
    pub expected_determinism: DeterminismClass,
    pub expected_replay: ReplayClass,
    pub expected_profile: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FabricPortBinding {
    pub key: FabricPortKey,
    pub class: FabricPortClass,
    pub implementation_profile: String,
    pub conformance_refs: Vec<String>,
    pub non_claims: Vec<super::FabricNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FabricPortRegistry {
    descriptors: Vec<FabricPortDescriptor>,
}

impl FabricPortRegistry {
    pub fn descriptors(&self) -> &[FabricPortDescriptor] {
        &self.descriptors
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FabricPortIssue {
    EmptyRegistry,
    TooManyPorts {
        actual: usize,
        maximum: usize,
    },
    DescriptorSchemaMismatch {
        actual: String,
        expected: String,
    },
    EmptyField(&'static str),
    MalformedField {
        field: &'static str,
        value: String,
    },
    TooManyFieldValues {
        field: &'static str,
        actual: usize,
        maximum: usize,
    },
    DuplicateFieldValue(&'static str),
    MalformedConformanceRef(String),
    MissingNonClaim(super::FabricNonClaim),
    DuplicatePort(FabricPortKey),
    UnknownPort(String),
    UnsupportedVersion {
        port_id: String,
        requested: String,
        available: Vec<String>,
    },
    DisabledPort(FabricPortKey),
    ClassMismatch {
        expected: FabricPortClass,
        actual: FabricPortClass,
    },
    MissingOperation(String),
    SchemaSetMismatch(&'static str),
    OverAuthorizingPort(super::FabricAuthority),
    ResourceUnavailable(FabricResource),
    DeterminismMismatch {
        expected: DeterminismClass,
        actual: DeterminismClass,
    },
    ReplayMismatch {
        expected: ReplayClass,
        actual: ReplayClass,
    },
    SilentProfileSubstitution {
        expected: String,
        actual: String,
    },
}

pub use kinds::*;
