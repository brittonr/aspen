//! Pure composite compatibility and admission of an acceleration descriptor against the running
//! group's exact base engine.
//!
//! Admission is opt-in and fail-closed. No selection leaves the base engine unwrapped; a group
//! manifest must select the descriptor explicitly; a silently defaulted, unknown, stale,
//! disabled, evidence-incomplete, wrong-base, wrong-membership, wrong-command-domain,
//! live-incompatible, or over-claiming descriptor never activates. Live selections always deny
//! while the live shell is unestablished; production selections deny unless the acceleration's own
//! production verdict (`verdict`) admits them, and composite admission supplies it no evidence,
//! benchmark verdict, or operator approval.

pub mod berth;
mod checks;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EvidenceKind {
    Model,
    ConflictFixtures,
    BaseOrdering,
    BaseLiveEngine,
    Simulation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Capability {
    DynamicMembership,
    LeadershipTransfer,
    ByzantineFaults,
    InteractiveTransactions,
    CrossGroupAtomicity,
    CommandClass,
    ReadMode,
    ReplicaCount,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum CompatibilityIssue {
    /// The acceleration's own production verdict denies.
    AccelerationProduction(super::verdict::ProductionIssue),
    BaseNotProductionAdmitted,
    BaseOrdering(crate::envelope::ProfileIssue),
    BaseProductionReceiptMismatch,
    ClaimOverreach,
    ConflictContract(super::charter::ClassifierContractIssue),
    Disabled,
    EmptyField(&'static str),
    EvidenceIncomplete(EvidenceKind),
    /// The experimental loopback harness selection names an environment other than loopback.
    #[cfg(feature = "test-fixtures")]
    ExperimentalHarnessOffLoopback,
    FallbackSubstitution,
    LiveIncompatible,
    LiveSelectionDenied,
    RecoveryPolicyIncomplete,
    ResourceEnvelopeUnbounded,
    /// The service profile does not bind the descriptor to the running Raft replica it names.
    ServiceBinding(berth::BindingIssue),
    SilentlyDefaulted,
    Stale,
    Unknown,
    UnsupportedCapability(Capability),
    UnsupportedSchema,
    WrongBase,
    WrongCommandDomain,
    WrongEnvironment,
    WrongMembership,
}

impl CompatibilityIssue {
    /// Issues that mean "acceleration unavailable here" rather than "descriptor misbound"; only
    /// these may fall back to the base path, and only when the descriptor's policy permits it.
    pub fn permits_fallback(self) -> bool {
        matches!(self, Self::Disabled | Self::Stale | Self::EvidenceIncomplete(_))
    }
}

impl core::fmt::Display for CompatibilityIssue {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::AccelerationProduction(issue) => write!(formatter, "acceleration-production:{issue}"),
            Self::BaseOrdering(issue) => write!(formatter, "base-ordering:{issue}"),
            Self::ConflictContract(issue) => write!(formatter, "conflict-contract:{issue}"),
            Self::EmptyField(field) => write!(formatter, "empty-field:{field}"),
            Self::EvidenceIncomplete(kind) => write!(formatter, "evidence-incomplete:{kind:?}"),
            Self::ServiceBinding(issue) => write!(formatter, "service-binding:{issue}"),
            Self::UnsupportedCapability(capability) => write!(formatter, "unsupported-capability:{capability:?}"),
            #[cfg(feature = "test-fixtures")]
            Self::ExperimentalHarnessOffLoopback => formatter.write_str("experimental-harness-off-loopback"),
            Self::BaseNotProductionAdmitted => formatter.write_str("base-not-production-admitted"),
            Self::BaseProductionReceiptMismatch => formatter.write_str("base-production-receipt-mismatch"),
            Self::ClaimOverreach => formatter.write_str("claim-overreach"),
            Self::Disabled => formatter.write_str("disabled"),
            Self::FallbackSubstitution => formatter.write_str("fallback-substitution"),
            Self::LiveIncompatible => formatter.write_str("live-incompatible"),
            Self::LiveSelectionDenied => formatter.write_str("live-selection-denied"),
            Self::RecoveryPolicyIncomplete => formatter.write_str("recovery-policy-incomplete"),
            Self::ResourceEnvelopeUnbounded => formatter.write_str("resource-envelope-unbounded"),
            Self::SilentlyDefaulted => formatter.write_str("silently-defaulted"),
            Self::Stale => formatter.write_str("stale"),
            Self::Unknown => formatter.write_str("unknown"),
            Self::UnsupportedSchema => formatter.write_str("unsupported-schema"),
            Self::WrongBase => formatter.write_str("wrong-base"),
            Self::WrongCommandDomain => formatter.write_str("wrong-command-domain"),
            Self::WrongEnvironment => formatter.write_str("wrong-environment"),
            Self::WrongMembership => formatter.write_str("wrong-membership"),
        }
    }
}

impl core::error::Error for CompatibilityIssue {}

mod intake {
    /// The running base engine, as observed from its admitted start plan and evidence.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct BaseEngineObservation {
        pub identity: crate::acceleration::blueprint::BaseEngineIdentity,
        pub live_engine: bool,
        pub ordering: crate::envelope::BaseOrderingPrerequisites,
        pub ordering_evidence_ref: alloc::string::String,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct GroupObservation {
        pub base: BaseEngineObservation,
        pub membership: alloc::collections::BTreeSet<alloc::string::String>,
        pub application_schema_ref: alloc::string::String,
        pub command_schema_ref: alloc::string::String,
        pub environment_ref: alloc::string::String,
    }

    /// A registered acceleration and its current generation.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct CatalogEntry {
        pub identity: crate::acceleration::blueprint::ProfileIdentity,
        pub current_generation: u64,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum GroupSelection<'a> {
        Absent,
        /// The group manifest names this descriptor.
        Explicit(&'a crate::acceleration::blueprint::ProfileDescriptor),
        /// A registry or inherited default supplied the descriptor; acceleration is opt-in only.
        Defaulted(&'a crate::acceleration::blueprint::ProfileDescriptor),
    }

    #[derive(Debug, Clone, Copy)]
    pub struct AdmissionInput<'a> {
        pub selection: GroupSelection<'a>,
        pub group: &'a GroupObservation,
        pub catalog: &'a [CatalogEntry],
    }
}

pub use self::intake::*;

/// The exact composite: the base engine stays the original and recovery path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedComposite {
    pub acceleration: super::blueprint::ProfileIdentity,
    pub base: super::blueprint::BaseEngineIdentity,
    pub selection: crate::envelope::SelectionMode,
    pub membership: alloc::collections::BTreeSet<alloc::string::String>,
    pub quorums: crate::envelope::DerivedQuorums,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SelectionDecision {
    /// No acceleration selected: the base engine runs unwrapped.
    BaseOnly,
    Admitted(AdmittedComposite),
    /// Acceleration unavailable and typed policy permits the base path; no fast-path traffic.
    FallbackToBase(alloc::vec::Vec<CompatibilityIssue>),
    Denied(alloc::vec::Vec<CompatibilityIssue>),
}

impl SelectionDecision {
    pub fn emits_fast_path_traffic(&self) -> bool {
        matches!(self, Self::Admitted(_))
    }

    pub fn issues(&self) -> &[CompatibilityIssue] {
        match self {
            Self::FallbackToBase(issues) | Self::Denied(issues) => issues,
            Self::BaseOnly | Self::Admitted(_) => &[],
        }
    }
}

// r[impl molten.consensus.fast_path_acceleration.profile]
// r[impl molten.consensus.fast_path_acceleration.compatibility]
// r[impl molten.consensus.fast_path_acceleration.base_prerequisites]
// r[impl molten.consensus.fast_path_acceleration.production_admission]
pub fn admit_acceleration<P: super::warrant::BaseProductionAdmissionPort>(
    input: &AdmissionInput<'_>,
    production: &P,
) -> SelectionDecision {
    let (descriptor, is_explicit) = match input.selection {
        GroupSelection::Absent => return SelectionDecision::BaseOnly,
        GroupSelection::Explicit(descriptor) => (descriptor, true),
        GroupSelection::Defaulted(descriptor) => (descriptor, false),
    };
    let mut issues = checks::descriptor_issues(descriptor);
    issues.extend(checks::catalog_issue(descriptor, input.catalog));
    issues.extend(checks::group_issues(descriptor, input.group));
    issues.extend(checks::selection_issues(descriptor, production));
    if !is_explicit {
        issues.push(CompatibilityIssue::SilentlyDefaulted);
    }
    issues.sort();
    issues.dedup();
    decide(descriptor, input.group, issues)
}

fn decide(
    descriptor: &super::blueprint::ProfileDescriptor,
    group: &GroupObservation,
    issues: alloc::vec::Vec<CompatibilityIssue>,
) -> SelectionDecision {
    let quorums = u32::try_from(group.membership.len()).ok().and_then(crate::envelope::derive_quorums);
    if let (true, Some(quorums)) = (issues.is_empty(), quorums) {
        return SelectionDecision::Admitted(AdmittedComposite {
            acceleration: descriptor.identity.clone(),
            base: descriptor.base.clone(),
            selection: descriptor.environment.selection,
            membership: group.membership.clone(),
            quorums,
        });
    }
    let is_fallback_policy = matches!(descriptor.fallback, super::blueprint::FallbackPolicy::OriginalPath { .. });
    let is_unavailable_only = !issues.is_empty() && issues.iter().all(|issue| issue.permits_fallback());
    if is_fallback_policy && is_unavailable_only {
        SelectionDecision::FallbackToBase(issues)
    } else {
        SelectionDecision::Denied(issues)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathAvailability {
    pub base_available: bool,
    pub fast_available: bool,
}

/// Base and fast-path availability are reported separately: a three-replica composite loses its
/// fast path with one replica while the base majority remains available.
// r[impl molten.consensus.fast_path_acceleration.compatibility]
pub fn path_availability(
    composite: &AdmittedComposite,
    reachable: &alloc::collections::BTreeSet<alloc::string::String>,
) -> PathAvailability {
    let live = composite.membership.intersection(reachable).count();
    PathAvailability {
        base_available: live >= composite.quorums.majority,
        fast_available: live >= composite.quorums.superquorum,
    }
}
