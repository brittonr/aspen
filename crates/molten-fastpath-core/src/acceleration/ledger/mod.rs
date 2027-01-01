//! Bounded semantic evidence of the consensus acceleration: profile and group admission, fast
//! commit ranges, fallback class counts, recovery sets and markers, view and epoch transitions,
//! aggregate health and resource use, benchmark decisions, and rollback state.
//!
//! Every payload is aggregate or boundary evidence. No payload exists for one fast
//! acknowledgement, replication packet, heartbeat, vote, or timer event, so the default profile
//! never requires a per-message authority receipt, and a packet trace cannot stand in for
//! semantic commit or recovery evidence. [`EvidenceRecord::canonical_material`] yields a
//! canonical value tree the shell hashes as packed Preserves; [`EvidenceRecord::validate`]
//! checks a record offline against the descriptor's resource envelope.

mod canon;
mod checks;
mod measure;

pub use canon::Material;
pub use checks::EvidenceIssue;
pub use measure::*;

pub const EVIDENCE_SCHEMA: &str = "molten.consensus.fastpath-acceleration-evidence.v1";

mod entries {
    /// What every record binds: the group and service, both engine profiles, the environment, and
    /// the configuration and fencing epochs it was observed under.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct EvidenceScope {
        pub group_ref: alloc::string::String,
        pub service_profile_ref: alloc::string::String,
        pub acceleration: crate::acceleration::blueprint::ProfileIdentity,
        pub generation: u64,
        pub base: crate::acceleration::blueprint::BaseEngineIdentity,
        pub environment_ref: alloc::string::String,
        pub config_epoch: u64,
        pub fencing_epoch: u64,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum AdmissionOutcome {
        BaseOnly,
        Admitted,
        FallbackToBase,
        Denied,
    }

    /// Profile and group admission: the decision, its typed reasons, and the replica binding.
    /// Quorum sizes are not recorded: they derive from the bound voters.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct AdmissionEvidence {
        pub selection: crate::envelope::SelectionMode,
        pub outcome: AdmissionOutcome,
        pub issues: alloc::vec::Vec<crate::acceleration::compose::CompatibilityIssue>,
        pub voters: alloc::collections::BTreeSet<alloc::string::String>,
        pub replica_profile_ref: alloc::string::String,
        pub placement_ref: alloc::string::String,
    }

    impl AdmissionEvidence {
        /// Record an admission decision for the replica binding it was made against.
        pub fn observe(
            decision: &crate::acceleration::compose::SelectionDecision,
            selection: crate::envelope::SelectionMode,
            replica: &crate::acceleration::compose::berth::ReplicaBinding,
        ) -> Self {
            let outcome = match decision {
                crate::acceleration::compose::SelectionDecision::BaseOnly => AdmissionOutcome::BaseOnly,
                crate::acceleration::compose::SelectionDecision::Admitted(_) => AdmissionOutcome::Admitted,
                crate::acceleration::compose::SelectionDecision::FallbackToBase(_) => AdmissionOutcome::FallbackToBase,
                crate::acceleration::compose::SelectionDecision::Denied(_) => AdmissionOutcome::Denied,
            };
            Self {
                selection,
                outcome,
                issues: decision.issues().to_vec(),
                voters: replica.voters.clone(),
                replica_profile_ref: replica.replica_profile_ref.clone(),
                placement_ref: replica.placement_ref.clone(),
            }
        }
    }

    /// A contiguous command-sequence range of one stable view, with how many of its positions
    /// committed on the fast path; one record however many acknowledgements it summarizes.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct CommitRange {
        pub acceleration_view: u64,
        pub base_term: u64,
        pub first_sequence: u64,
        pub last_sequence: u64,
        pub fast_committed: u64,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum FallbackClass {
        Attempt(crate::quorate::FallbackReason),
        RoutedOriginalOnly,
        ResourceExhausted,
        FastPathUnavailable,
    }

    /// Fallback counts per class over one named observation window.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct FallbackTally {
        pub window_ref: alloc::string::String,
        pub acceleration_view: u64,
        pub base_term: u64,
        pub counts: alloc::collections::BTreeMap<FallbackClass, u64>,
    }

    /// A completed view-change recovery: the ordered recovery set from the last normal view, the
    /// original-path marker, and the base log index at which that marker committed.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RecoveryEvidence {
        pub last_normal_view: u64,
        pub resumed_view: u64,
        pub base_term: u64,
        pub ordered: alloc::vec::Vec<crate::quorate::OperationIdentity>,
        pub marker_ref: alloc::string::String,
        pub marker_index: u64,
    }

    /// A rollback: the enablement posture moves to disabled under the descriptor's rollback
    /// posture.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RollbackEvidence {
        pub rollback_posture_ref: alloc::string::String,
        pub reason_ref: alloc::string::String,
        pub from: crate::acceleration::blueprint::EnablementPosture,
        pub to: crate::acceleration::blueprint::EnablementPosture,
    }
}

pub use self::entries::*;

mod readings {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ViewEpoch {
        pub acceleration_view: u64,
        pub base_term: u64,
        pub fencing_epoch: u64,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum ViewCause {
        BaseViewChange,
        RecoveryResumed,
        FencingAdvanced,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ViewTransition {
        pub from: ViewEpoch,
        pub to: ViewEpoch,
        pub cause: ViewCause,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct LatencySummary {
        pub samples: u64,
        pub p50_micros: u64,
        pub p99_micros: u64,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct ResourcePeaks {
        pub inflight_fast_attempts: u32,
        pub recovery_set: u32,
        pub fanout: u32,
    }

    /// Aggregate attempt, success, fallback, conflict, latency, availability, and resource
    /// observations over one window of caller-provided ticks.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct AggregateWindow {
        pub window_ref: alloc::string::String,
        pub first_tick: u64,
        pub last_tick: u64,
        pub attempts: u64,
        pub fast_commits: u64,
        pub fallbacks: u64,
        pub conflicts: u64,
        pub fast_latency: LatencySummary,
        pub base_latency: LatencySummary,
        pub availability: crate::acceleration::compose::PathAvailability,
        pub peaks: ResourcePeaks,
    }
}

pub use self::readings::*;

// r[impl molten.consensus.fast_path_acceleration.evidence]
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EvidencePayload {
    Admission(AdmissionEvidence),
    FastCommitRange(CommitRange),
    Fallback(FallbackTally),
    Recovery(RecoveryEvidence),
    ViewTransition(ViewTransition),
    AggregateHealth(AggregateWindow),
    Benchmark(BenchmarkDecision),
    Rollback(RollbackEvidence),
}

/// One canonical evidence record. Every payload except admission names the admission evidence it
/// ran under, so an offline verifier can bind it to the decision.
// r[impl molten.consensus.fast_path_acceleration.evidence]
// r[impl molten.consensus.fast_path_acceleration.nonclaims]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceRecord {
    pub scope: EvidenceScope,
    pub admission_ref: Option<alloc::string::String>,
    pub payload: EvidencePayload,
    pub non_claims: alloc::collections::BTreeSet<alloc::string::String>,
}
