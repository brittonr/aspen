//! Policy, authority, observation, decision, and error types for `#![no_std]` eBPF containment.

/// Candidate policy manifest update validated before admitting an auto-containment policy.
///
/// Wave 2 note: `policy_authority_ref` carries the canonical `blake3:` authority digest for the
/// update; when wiring `molten-capability-authority-core` in Wave 2, policy admission MUST bind
/// this update to a verified typed capability-authority witness so unauthenticated callers cannot
/// rotate `pinned_rescue_digests`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoContainmentPolicyUpdate {
    pub policy_ref: alloc::string::String,
    pub policy_authority_ref: alloc::string::String,
    pub is_enabled: bool,
    pub is_override_builtin_rescue_requested: bool,
    pub requested_allowlist_removals: alloc::vec::Vec<alloc::string::String>,
    pub pinned_rescue_digests: alloc::vec::Vec<super::allowlist::PinnedRescueBinaryDigest>,
    pub allow_mantle_store_prefix: bool,
    pub revocation_slo_ms: u64,
}

/// Validated, immutable auto-containment policy carrying pinned digests for every compile-time
/// [`super::allowlist::PROTECTED_RESCUE_ALLOWLIST`] entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedAutoContainmentPolicy {
    pub(super) policy_ref: alloc::string::String,
    pub(super) is_enabled: bool,
    pub(super) pinned_rescue_digests: alloc::vec::Vec<super::allowlist::PinnedRescueBinaryDigest>,
    pub(super) allow_mantle_store_prefix: bool,
    pub(super) revocation_slo_ms: u64,
}

impl AdmittedAutoContainmentPolicy {
    #[must_use]
    pub fn policy_ref(&self) -> &str {
        &self.policy_ref
    }

    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.is_enabled
    }

    #[must_use]
    pub const fn revocation_slo_ms(&self) -> u64 {
        self.revocation_slo_ms
    }

    #[must_use]
    pub fn pinned_rescue_digests(&self) -> &[super::allowlist::PinnedRescueBinaryDigest] {
        &self.pinned_rescue_digests
    }
}

/// Explicit capability grant required before any automatic unit quarantine may execute.
///
/// Raw eBPF observations NEVER carry or substitute for this grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainmentAuthorityGrant {
    pub authority_ref: alloc::string::String,
    pub is_explicit_containment_authority: bool,
    pub forbids_bpf_loader_mutation: bool,
    pub granted_at_tick: u64,
    pub expires_at_tick: u64,
}

/// Completeness status of the bounded Linux eBPF observation window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum EbpfObservationWindowStatus {
    Complete,
    PartialLossy,
    Corrupt,
}

/// Classification of the triggering eBPF anomaly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum EbpfContainmentTriggerKind {
    NonStoreExecve,
    TamperedUnitDigestMismatch,
    ExplicitRescueAnomalyProbe,
}

impl EbpfContainmentTriggerKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NonStoreExecve => "non-store-execve",
            Self::TamperedUnitDigestMismatch => "tampered-unit-digest-mismatch",
            Self::ExplicitRescueAnomalyProbe => "explicit-rescue-anomaly-probe",
        }
    }
}

/// Bounded eBPF host observation evaluated by [`super::eval::evaluate_ebpf_containment`].
///
/// Note: `spoofable_comm` is retained solely as an untrusted telemetry field and is NEVER consulted
/// by [`super::allowlist::PROTECTED_RESCUE_ALLOWLIST`] matching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EbpfContainmentObservation {
    pub window_ref: alloc::string::String,
    pub window_status: EbpfObservationWindowStatus,
    pub observed_at_tick: u64,
    pub unit_name: alloc::string::String,
    pub cgroup_path: alloc::string::String,
    pub spoofable_comm: alloc::string::String,
    pub executable_path: alloc::string::String,
    pub expected_binary_digest_ref: Option<alloc::string::String>,
    pub observed_binary_digest_ref: Option<alloc::string::String>,
    pub is_anomaly_flagged: bool,
    pub active_lease_refs: alloc::vec::Vec<alloc::string::String>,
    pub active_session_refs: alloc::vec::Vec<alloc::string::String>,
    pub active_stream_refs: alloc::vec::Vec<alloc::string::String>,
    pub active_assertion_refs: alloc::vec::Vec<alloc::string::String>,
}

/// Reason why auto-containment remained audit-only instead of executing quarantine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContainmentAuditReason {
    PolicyDisabled,
    PartialOrCorruptWindow,
    MissingContainmentAuthority,
    ExpiredContainmentAuthority,
    BpfLoaderMutationForbidden,
}

/// Canonical quarantine-and-revoke plan emitted for a non-protected offending unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainmentActionPlan {
    pub schema: alloc::string::String,
    pub target_unit: alloc::string::String,
    pub target_cgroup: alloc::string::String,
    pub trigger_kind: EbpfContainmentTriggerKind,
    pub authority_ref: alloc::string::String,
    pub window_ref: alloc::string::String,
    pub revoke_lease_refs: alloc::vec::Vec<alloc::string::String>,
    pub revoke_session_refs: alloc::vec::Vec<alloc::string::String>,
    pub fence_stream_refs: alloc::vec::Vec<alloc::string::String>,
    pub retract_assertion_refs: alloc::vec::Vec<alloc::string::String>,
    pub revocation_slo_ms: u64,
    pub requires_replay_complete_capsule: bool,
    pub forbids_bpf_loader_mutation: bool,
    pub plan_ref: alloc::string::String,
}

/// Pure deterministic containment decision emitted by [`super::eval::evaluate_ebpf_containment`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContainmentDecision {
    NoActionBenign,
    ProtectedRescueExempt {
        rescue_id: &'static str,
        critical_alert_code: &'static str,
        allow_readonly_forensic_capture: bool,
    },
    AuditOnlyDenial {
        reason: ContainmentAuditReason,
        trigger_kind: Option<EbpfContainmentTriggerKind>,
    },
    QuarantineAndRevoke(alloc::boxed::Box<ContainmentActionPlan>),
}

/// Fail-closed policy or structural error for eBPF auto-containment evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum ContainmentPolicyError {
    ProtectedRescueInvariantViolation,
    InvalidPolicyRef,
    InvalidRevocationSlo,
    InvalidPinnedRescueDigest,
    MissingPinnedRescueEntry,
    DuplicatePinnedRescueEntry,
    InvalidObservationRef,
    ObservationCollectionLimitExceeded,
}

impl ContainmentPolicyError {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::ProtectedRescueInvariantViolation => "ebpf-protected-rescue-invariant-violation",
            Self::InvalidPolicyRef => "ebpf-invalid-policy-ref",
            Self::InvalidRevocationSlo => "ebpf-invalid-revocation-slo",
            Self::InvalidPinnedRescueDigest => "ebpf-invalid-pinned-rescue-digest",
            Self::MissingPinnedRescueEntry => "ebpf-missing-pinned-rescue-entry",
            Self::DuplicatePinnedRescueEntry => "ebpf-duplicate-pinned-rescue-entry",
            Self::InvalidObservationRef => "ebpf-invalid-observation-ref",
            Self::ObservationCollectionLimitExceeded => "ebpf-observation-collection-limit-exceeded",
        }
    }
}
