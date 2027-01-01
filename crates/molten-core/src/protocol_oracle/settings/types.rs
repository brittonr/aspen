#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// The safety level a result belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum SafetyLevel {
    /// One participant's transition from its previous projection.
    Local,
    /// Two participants at one shared logical position.
    Pairwise,
    /// Every participant of a service at one logical position.
    Cohort,
    /// A recovered participant against its own pre-recovery projections.
    Durability,
}

impl SafetyLevel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Pairwise => "pairwise",
            Self::Cohort => "cohort",
            Self::Durability => "durability",
        }
    }
}

/// Which logical position an extension uses for a service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicalPositionKind {
    Version,
    NextOffset,
    TransitionCount,
}

/// Whether physical bytes take part in agreement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicalLayout {
    /// Only semantic projections are compared.
    SemanticOnly,
    /// The adapter promises a canonical physical layout; physical refs must also match.
    CanonicalPhysical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletenessMode {
    /// Every source sequence of every observed participant must be present.
    Lossless,
    /// Sources may be sampled; gaps do not mark the cohort incomplete.
    Sampled,
}

/// The projection fields a novelty identity is computed over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum NoveltyField {
    Service,
    Participant,
    TransitionClass,
    LogicalPosition,
    State,
    Durability,
    Progress,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OracleIdentity {
    pub oracle_id: String,
    pub version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceProfile {
    pub service: String,
    pub logical_position: LogicalPositionKind,
    pub safety: Vec<SafetyLevel>,
    pub physical_layout: PhysicalLayout,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParticipantProfile {
    pub participant: String,
    pub service: String,
    pub is_required: bool,
}

/// The stabilization facts a liveness evaluation requires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LivenessPreconditions {
    pub requires_readiness: bool,
    pub requires_membership: bool,
    pub disruptive_faults_block: bool,
    pub requires_durability: bool,
    pub virtual_progress_horizon: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CounterSchema {
    pub name: String,
    pub resets_on_generation: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectionBounds {
    pub max_records: u32,
    pub max_state_bytes: u32,
    pub max_total_bytes: u64,
    pub max_participants: u32,
    pub max_counters: u32,
}

/// The typed oracle profile exported from `config/protocol-oracle/profile.ncl`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolOracleProfile {
    pub profile_id: String,
    pub oracle: OracleIdentity,
    pub oracle_ref: String,
    pub services: Vec<ServiceProfile>,
    pub participants: Vec<ParticipantProfile>,
    pub completeness: CompletenessMode,
    pub liveness: LivenessPreconditions,
    pub novelty_fields: Vec<NoveltyField>,
    pub counters: Vec<CounterSchema>,
    pub bounds: ProjectionBounds,
    pub non_claims: Vec<String>,
}

impl ProtocolOracleProfile {
    pub fn service(&self, service: &str) -> Option<&ServiceProfile> {
        self.services.iter().find(|candidate| candidate.service == service)
    }

    pub fn participant(&self, participant: &str) -> Option<&ParticipantProfile> {
        self.participants.iter().find(|candidate| candidate.participant == participant)
    }
}
