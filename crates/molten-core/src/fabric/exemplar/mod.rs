#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod checks;
#[cfg(test)]
mod tests;

pub use checks::*;

pub const FABRIC_REFERENCE_MATRIX_SCHEMA: &str = "molten.fabric.reference-matrix.v1";

const REFERENCE_SYSTEM_COUNT: usize = 3;
const BASE_CAPABILITY_COUNT: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ReferenceSystemKind {
    TransactionalKeyValue,
    ReplicatedLog,
    DistributedScheduler,
}

impl ReferenceSystemKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TransactionalKeyValue => "transactional-key-value",
            Self::ReplicatedLog => "replicated-log",
            Self::DistributedScheduler => "distributed-scheduler",
        }
    }
}

pub const REQUIRED_REFERENCE_SYSTEMS: [ReferenceSystemKind; REFERENCE_SYSTEM_COUNT] = [
    ReferenceSystemKind::TransactionalKeyValue,
    ReferenceSystemKind::ReplicatedLog,
    ReferenceSystemKind::DistributedScheduler,
];

pub const BASE_REFERENCE_CAPABILITIES: [super::FabricPortClass; BASE_CAPABILITY_COUNT] = [
    super::FabricPortClass::Authority,
    super::FabricPortClass::Resources,
    super::FabricPortClass::DurableState,
    super::FabricPortClass::Transport,
    super::FabricPortClass::Scheduling,
    super::FabricPortClass::Simulation,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ReferenceSemantic {
    TransactionIsolation,
    ConflictResolution,
    ConsumerOffsets,
    LogRetention,
    SchedulingPolicy,
    TaskOwnership,
}

impl ReferenceSemantic {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TransactionIsolation => "transaction-isolation",
            Self::ConflictResolution => "conflict-resolution",
            Self::ConsumerOffsets => "consumer-offsets",
            Self::LogRetention => "log-retention",
            Self::SchedulingPolicy => "scheduling-policy",
            Self::TaskOwnership => "task-ownership",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum SemanticOwner {
    FabricCore,
    SystemExtension,
}

impl SemanticOwner {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FabricCore => "fabric-core",
            Self::SystemExtension => "system-extension",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticOwnership {
    pub semantic: ReferenceSemantic,
    pub owner: SemanticOwner,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceSystemMatrix {
    pub schema: String,
    pub system: ReferenceSystemKind,
    pub capabilities: Vec<super::FabricPortClass>,
    pub semantics: Vec<SemanticOwnership>,
    pub ambient_accesses: Vec<String>,
    pub non_claims: Vec<super::FabricNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceMatrixSummary {
    pub matrices: Vec<ReferenceSystemMatrix>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReferenceMatrixIssue {
    TooManyMatrices {
        actual: usize,
        maximum: usize,
    },
    DuplicateSystem(ReferenceSystemKind),
    MissingSystem(ReferenceSystemKind),
    SchemaMismatch {
        system: ReferenceSystemKind,
        actual: String,
        expected: String,
    },
    TooManyCapabilities {
        system: ReferenceSystemKind,
        actual: usize,
        maximum: usize,
    },
    DuplicateCapability(ReferenceSystemKind),
    MissingCapability {
        system: ReferenceSystemKind,
        capability: super::FabricPortClass,
    },
    TooManySemantics {
        system: ReferenceSystemKind,
        actual: usize,
        maximum: usize,
    },
    DuplicateSemantic {
        system: ReferenceSystemKind,
        semantic: ReferenceSemantic,
    },
    MissingExtensionSemantic {
        system: ReferenceSystemKind,
        semantic: ReferenceSemantic,
    },
    SemanticLeakedIntoCore {
        system: ReferenceSystemKind,
        semantic: ReferenceSemantic,
    },
    TooManyAmbientAccesses {
        system: ReferenceSystemKind,
        actual: usize,
        maximum: usize,
    },
    AmbientAccessBypass {
        system: ReferenceSystemKind,
        access: String,
    },
    DuplicateNonClaim(ReferenceSystemKind),
    MissingNonClaim {
        system: ReferenceSystemKind,
        non_claim: super::FabricNonClaim,
    },
}
