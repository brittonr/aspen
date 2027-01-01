//! Typed consensus acceleration descriptors: the Rust mirror of the Nickel contract in
//! `config/consensus-fastpath/acceleration-contracts.ncl`.
//!
//! A descriptor binds one optional acceleration to an exact base engine. It never names a new
//! ordering authority: the base engine remains the original and recovery path, and a descriptor
//! that is absent, disabled, or denied leaves that base engine unchanged.

mod constants {
    pub const ACCELERATION_DESCRIPTOR_SCHEMA: &str = "molten.consensus.fastpath-acceleration-descriptor.v1";
    /// The live base engine every initial acceleration descriptor composes with: three static
    /// voters run `live-raft-static-v1`, five static voters run `live-raft-static-5-v1`.
    pub const LIVE_RAFT_ALGORITHM_PROFILE: &str = "raft";
    pub const LIVE_RAFT_IMPLEMENTATION_PROFILE: &str = "live-raft-static-v1";
    pub const LIVE_RAFT_FIVE_VOTER_IMPLEMENTATION_PROFILE: &str = "live-raft-static-5-v1";
    /// The only claim an acceleration descriptor may make while production admission is
    /// unestablished.
    pub const EXPERIMENTAL_DEFAULT_OFF_CLAIM: &str = "experimental-default-off";
}

pub use self::constants::*;

const THREE_VOTERS: usize = 3;
const FIVE_VOTERS: usize = 5;

mod kinds {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub enum MembershipMode {
        Static,
        Dynamic,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub enum FaultModel {
        CrashFault,
        Byzantine,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub enum CommandClass {
        PointRead,
        PointWrite,
        PointDelete,
        Range,
        Predicate,
        Conditional,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub enum ReadMode {
        LogOrdered,
        LeaseLocal,
        Stale,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum EnablementPosture {
        Disabled,
        Enabled,
    }

    /// What happens when admission finds the acceleration unavailable. `OriginalPath` must name the
    /// descriptor's own base implementation; naming any other engine is a substitution.
    #[derive(Debug, Clone, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum FallbackPolicy {
        OriginalPath {
            base_implementation_profile: alloc::string::String,
        },
        Deny,
    }
}

pub use self::kinds::*;

mod parts {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
    pub struct ProfileIdentity {
        pub acceleration_id: alloc::string::String,
        pub version: u32,
    }

    /// The exact base engine a descriptor composes with; `implementation_ref` pins the
    /// build/profile revision, so a different version of the same implementation is a different
    /// base.
    #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
    pub struct BaseEngineIdentity {
        pub algorithm_profile: alloc::string::String,
        pub implementation_profile: alloc::string::String,
        pub implementation_ref: alloc::string::String,
    }

    /// The composition obligations of the checked hazard model; every flag must hold.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct QuorumRecoveryPolicy {
        pub same_view_superquorum: bool,
        pub all_active_proposer_promises: bool,
        pub independent_acceleration_view: bool,
        pub recovery_marker_via_base_log: bool,
        pub recovery_before_new_view: bool,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CapabilityScope {
        pub membership: MembershipMode,
        pub fault_model: FaultModel,
        pub leadership_transfer: bool,
        pub interactive_transactions: bool,
        pub cross_group_atomicity: bool,
        pub command_classes: alloc::collections::BTreeSet<CommandClass>,
        pub read_modes: alloc::collections::BTreeSet<ReadMode>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct TopologyScope {
        pub replicas: alloc::collections::BTreeSet<alloc::string::String>,
        pub placement_ref: alloc::string::String,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct EnvironmentScope {
        pub environment_ref: alloc::string::String,
        pub selection: crate::envelope::SelectionMode,
    }

    /// Structural bounds on fast-path state; benefit thresholds live in typed routing policy.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ResourceEnvelope {
        pub max_inflight_fast_attempts: u32,
        pub max_recovery_set: u32,
        pub max_fanout_per_attempt: u32,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct EvidenceRefs {
        /// The archived hazard-model profile for this replica count.
        pub model_profile: alloc::string::String,
        pub model_run_ref: alloc::string::String,
        pub conflict_fixtures_ref: alloc::string::String,
        /// Must equal the running base engine's ordering-prerequisite evidence.
        pub base_ordering_ref: alloc::string::String,
        /// Distinct-process evidence that the exact base engine runs live.
        pub base_live_engine_ref: alloc::string::String,
        pub simulation_ref: Option<alloc::string::String>,
    }
}

pub use self::parts::*;

// r[impl molten.consensus.fast_path_acceleration.profile]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileDescriptor {
    pub schema: alloc::string::String,
    pub identity: ProfileIdentity,
    /// Registry generation; an older generation than the catalog's current one is stale.
    pub generation: u64,
    pub base: BaseEngineIdentity,
    pub compatibility_cohort_ref: alloc::string::String,
    pub conflict_contract: crate::acceleration::charter::ConflictClassifierContract,
    pub quorum_recovery: QuorumRecoveryPolicy,
    pub capabilities: CapabilityScope,
    pub topology: TopologyScope,
    pub environment: EnvironmentScope,
    pub resources: ResourceEnvelope,
    pub routing_profile_ref: alloc::string::String,
    pub evidence: EvidenceRefs,
    pub enablement: EnablementPosture,
    pub fallback: FallbackPolicy,
    pub rollback_posture_ref: alloc::string::String,
    pub claim_profile: alloc::string::String,
    pub non_claims: alloc::collections::BTreeSet<alloc::string::String>,
}

/// Command classes the initial point-key conflict contract can classify.
pub fn supported_command_classes() -> &'static [CommandClass] {
    &[
        CommandClass::PointRead,
        CommandClass::PointWrite,
        CommandClass::PointDelete,
    ]
}

pub fn supported_read_modes() -> &'static [ReadMode] {
    &[ReadMode::LogOrdered]
}

/// The exact live base implementation profile a descriptor over these static voters must compose
/// with; no other voter count has a live base.
// r[impl molten.consensus.fast_path_acceleration.compatibility]
pub fn live_raft_implementation_profile(
    voters: &alloc::collections::BTreeSet<alloc::string::String>,
) -> Option<&'static str> {
    match voters.len() {
        THREE_VOTERS => Some(LIVE_RAFT_IMPLEMENTATION_PROFILE),
        FIVE_VOTERS => Some(LIVE_RAFT_FIVE_VOTER_IMPLEMENTATION_PROFILE),
        _ => None,
    }
}

// r[impl molten.consensus.fast_path_acceleration.nonclaims]
pub fn required_non_claims() -> &'static [&'static str] {
    &[
        "no-production-admission",
        "no-dynamic-membership",
        "no-leadership-transfer",
        "no-byzantine-tolerance",
        "no-interactive-transactions",
        "no-cross-group-atomicity",
        "no-global-ordering",
        "no-extension-semantic-proof",
        "no-performance-proof",
        "no-release-readiness",
    ]
}
