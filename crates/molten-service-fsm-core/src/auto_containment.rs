//! Pure `#![no_std]` continuous Linux eBPF auto-containment policy evaluator and compile-time,
//! non-overridable [`PROTECTED_RESCUE_ALLOWLIST`].
//!
//! # Security Invariants
//! 1. **Compile-time non-overridable rescue allowlist:** [`PROTECTED_RESCUE_ALLOWLIST`] is a
//!    `const` table compiled into this `#![no_std]` core. Runtime policy reloads, manifests, remote
//!    control-plane commands, or Raft updates MUST NOT remove, weaken, or override any entry.
//! 2. **Anti-spoofing match discipline:** Protected rescue exemption NEVER matches on spoofable
//!    process `comm` (`PR_SET_NAME`), `argv[0]`, or bare executable basenames. A target matches
//!    [`PROTECTED_RESCUE_ALLOWLIST`] ONLY when ALL of the following hold simultaneously:
//!    - systemd unit and cgroup v2 path match the compiled entry,
//!    - executable path is a canonical immutable `/nix/store/<store-entry>/...` path with zero path
//!      traversal (`..`), matching the entry's expected immutable binary suffix, AND
//!    - the kernel-observed BLAKE3 binary digest matches the generation-pinned immutable digest for
//!      that rescue entry.
//! 3. **Read-only eBPF boundary & explicit authority:** Raw telemetry alone NEVER grants ambient
//!    mutation authority. Automatic quarantine requires an active, non-expired
//!    [`ContainmentAuthorityGrant`] with `forbids_bpf_loader_mutation == true` and a complete,
//!    uncorrupted observation window.

use molten_preserves_core::build::canonical_hash;
use molten_preserves_core::build::record;
use molten_preserves_core::build::string;
use molten_preserves_core::model::PackedValue;

fn field_string(label: &str, value: &str) -> PackedValue {
    record(label, vec![string(value)])
}

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Hard SLO ceiling in milliseconds for fleet-wide mid-stream capability revocation over
/// `molten/observe/1`.
pub const MAX_CONTAINMENT_REVOCATION_SLO_MS: u64 = 100;
/// Maximum number of active lease/session/stream/assertion refs carried in one observation.
pub const MAX_CONTAINMENT_REFS: u64 = 256;
/// Maximum byte length of canonical text fields in eBPF containment records.
pub const MAX_CONTAINMENT_TEXT_BYTES: u64 = 512;
/// Canonical schema tag for [`ContainmentActionPlan`] canonical digest hashing.
pub const CONTAINMENT_ACTION_PLAN_SCHEMA: &str = "molten.ebpf.auto-containment-plan.v1";

const NIX_STORE_PREFIX: &str = "/nix/store/";
const MANTLE_STORE_PREFIX: &str = "/mantle/store/";
const BLAKE3_PREFIX: &str = "blake3:";

/// Unit-name matching discipline for a compile-time protected rescue entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProtectedUnitMatch {
    Exact(&'static str),
    Prefix(&'static str),
}

/// One compile-time, non-overridable protected rescue allowlist rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtectedRescueEntry {
    pub rescue_id: &'static str,
    pub unit_match: ProtectedUnitMatch,
    pub cgroup_prefix: &'static str,
    pub required_store_prefix: &'static str,
    pub required_store_binary_suffix: &'static str,
    pub critical_alert_code: &'static str,
}

/// Compile-time, non-overridable protected rescue allowlist unconditionally exempting
/// `onixos-rescue-iroh`, local serial/TTY consoles, and break-glass local recovery binaries
/// verified by immutable `/nix/store/...` path + BLAKE3 digest + systemd unit/cgroup.
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
pub const PROTECTED_RESCUE_ALLOWLIST: &[ProtectedRescueEntry] = &[
    ProtectedRescueEntry {
        rescue_id: "onixos-rescue-iroh",
        unit_match: ProtectedUnitMatch::Exact("onixos-rescue-iroh.service"),
        cgroup_prefix: "system.slice/onixos-rescue-iroh.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/onixos-rescue-iroh",
        critical_alert_code: "protected-rescue-exempt-onixos-rescue-iroh",
    },
    ProtectedRescueEntry {
        rescue_id: "local-serial-getty",
        unit_match: ProtectedUnitMatch::Prefix("serial-getty@"),
        cgroup_prefix: "system.slice/system-serial\\x2dgetty.slice",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/sbin/agetty",
        critical_alert_code: "protected-rescue-exempt-serial-getty",
    },
    ProtectedRescueEntry {
        rescue_id: "local-tty-getty",
        unit_match: ProtectedUnitMatch::Prefix("getty@tty"),
        cgroup_prefix: "system.slice/system-getty.slice",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/sbin/agetty",
        critical_alert_code: "protected-rescue-exempt-tty-getty",
    },
    ProtectedRescueEntry {
        rescue_id: "local-emergency-console",
        unit_match: ProtectedUnitMatch::Exact("emergency.service"),
        cgroup_prefix: "system.slice/emergency.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/sh",
        critical_alert_code: "protected-rescue-exempt-emergency-console",
    },
    ProtectedRescueEntry {
        rescue_id: "local-rescue-console",
        unit_match: ProtectedUnitMatch::Exact("rescue.service"),
        cgroup_prefix: "system.slice/rescue.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/sh",
        critical_alert_code: "protected-rescue-exempt-rescue-console",
    },
    ProtectedRescueEntry {
        rescue_id: "aspen-break-glass-recovery",
        unit_match: ProtectedUnitMatch::Exact("aspen-break-glass-recovery.service"),
        cgroup_prefix: "system.slice/aspen-break-glass-recovery.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/aspen-break-glass-recovery",
        critical_alert_code: "protected-rescue-exempt-break-glass-recovery",
    },
    ProtectedRescueEntry {
        rescue_id: "aspen-console-hardware-recovery",
        unit_match: ProtectedUnitMatch::Exact("aspen-console-hardware-recovery.service"),
        cgroup_prefix: "system.slice/aspen-console-hardware-recovery.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/aspen-console-hardware-recovery",
        critical_alert_code: "protected-rescue-exempt-hardware-console-recovery",
    },
];

/// Generation-pinned immutable `/nix/store/...` binary digest bound to one compiled
/// [`ProtectedRescueEntry::rescue_id`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedRescueBinaryDigest {
    pub rescue_id: String,
    pub immutable_store_path: String,
    pub binary_digest_ref: String,
}

/// Candidate policy manifest update validated before admitting an auto-containment policy.
///
/// Wave 2 note: `policy_authority_ref` carries the canonical `blake3:` authority digest for the
/// update; when wiring `molten-capability-authority-core` in Wave 2, policy admission MUST bind
/// this update to a verified typed capability-authority witness so unauthenticated callers cannot
/// rotate `pinned_rescue_digests`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoContainmentPolicyUpdate {
    pub policy_ref: String,
    pub policy_authority_ref: String,
    pub is_enabled: bool,
    pub is_override_builtin_rescue_requested: bool,
    pub requested_allowlist_removals: Vec<String>,
    pub pinned_rescue_digests: Vec<PinnedRescueBinaryDigest>,
    pub allow_mantle_store_prefix: bool,
    pub revocation_slo_ms: u64,
}

/// Validated, immutable auto-containment policy carrying pinned digests for every compile-time
/// [`PROTECTED_RESCUE_ALLOWLIST`] entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedAutoContainmentPolicy {
    policy_ref: String,
    is_enabled: bool,
    pinned_rescue_digests: Vec<PinnedRescueBinaryDigest>,
    allow_mantle_store_prefix: bool,
    revocation_slo_ms: u64,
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
    pub fn pinned_rescue_digests(&self) -> &[PinnedRescueBinaryDigest] {
        &self.pinned_rescue_digests
    }
}

/// Explicit capability grant required before any automatic unit quarantine may execute.
///
/// Raw eBPF observations NEVER carry or substitute for this grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainmentAuthorityGrant {
    pub authority_ref: String,
    pub is_explicit_containment_authority: bool,
    pub forbids_bpf_loader_mutation: bool,
    pub granted_at_tick: u64,
    pub expires_at_tick: u64,
}

/// Completeness status of the bounded Linux eBPF observation window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EbpfObservationWindowStatus {
    Complete,
    PartialLossy,
    Corrupt,
}

/// Classification of the triggering eBPF anomaly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

/// Bounded eBPF host observation evaluated by [`evaluate_ebpf_containment`].
///
/// Note: `spoofable_comm` is retained solely as an untrusted telemetry field and is NEVER consulted
/// by [`PROTECTED_RESCUE_ALLOWLIST`] matching.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EbpfContainmentObservation {
    pub window_ref: String,
    pub window_status: EbpfObservationWindowStatus,
    pub observed_at_tick: u64,
    pub unit_name: String,
    pub cgroup_path: String,
    pub spoofable_comm: String,
    pub executable_path: String,
    pub expected_binary_digest_ref: Option<String>,
    pub observed_binary_digest_ref: Option<String>,
    pub is_anomaly_flagged: bool,
    pub active_lease_refs: Vec<String>,
    pub active_session_refs: Vec<String>,
    pub active_stream_refs: Vec<String>,
    pub active_assertion_refs: Vec<String>,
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
    pub schema: String,
    pub target_unit: String,
    pub target_cgroup: String,
    pub trigger_kind: EbpfContainmentTriggerKind,
    pub authority_ref: String,
    pub window_ref: String,
    pub revoke_lease_refs: Vec<String>,
    pub revoke_session_refs: Vec<String>,
    pub fence_stream_refs: Vec<String>,
    pub retract_assertion_refs: Vec<String>,
    pub revocation_slo_ms: u64,
    pub requires_replay_complete_capsule: bool,
    pub forbids_bpf_loader_mutation: bool,
    pub plan_ref: String,
}

/// Pure deterministic containment decision emitted by [`evaluate_ebpf_containment`].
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
    QuarantineAndRevoke(Box<ContainmentActionPlan>),
}

/// Fail-closed policy or structural error for eBPF auto-containment evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

/// Validate a runtime auto-containment policy update fail-closed.
///
/// Any attempt to override, empty, or strip ANY entry of [`PROTECTED_RESCUE_ALLOWLIST`] or omit
/// its pinned immutable `/nix/store/...` digest denies fail-closed with
/// [`ContainmentPolicyError::ProtectedRescueInvariantViolation`].
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
pub fn validate_auto_containment_policy_update(
    update: &AutoContainmentPolicyUpdate,
) -> Result<AdmittedAutoContainmentPolicy, ContainmentPolicyError> {
    if !is_canonical_blake3_ref(&update.policy_ref) || !is_canonical_blake3_ref(&update.policy_authority_ref) {
        return Err(ContainmentPolicyError::InvalidPolicyRef);
    }
    if update.revocation_slo_ms == 0 || update.revocation_slo_ms > MAX_CONTAINMENT_REVOCATION_SLO_MS {
        return Err(ContainmentPolicyError::InvalidRevocationSlo);
    }
    if update.is_override_builtin_rescue_requested {
        return Err(ContainmentPolicyError::ProtectedRescueInvariantViolation);
    }
    for removal in &update.requested_allowlist_removals {
        if removal_targets_protected_rescue(removal) {
            return Err(ContainmentPolicyError::ProtectedRescueInvariantViolation);
        }
    }
    validate_pinned_rescue_digests(&update.pinned_rescue_digests)?;

    Ok(AdmittedAutoContainmentPolicy {
        policy_ref: update.policy_ref.clone(),
        is_enabled: update.is_enabled,
        pinned_rescue_digests: update.pinned_rescue_digests.clone(),
        allow_mantle_store_prefix: update.allow_mantle_store_prefix,
        revocation_slo_ms: update.revocation_slo_ms,
    })
}

/// Match an observation strictly against [`PROTECTED_RESCUE_ALLOWLIST`] using ONLY immutable
/// `/nix/store/...` path + verified BLAKE3 digest + systemd unit/cgroup (NEVER `spoofable_comm`
/// or bare basename).
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
#[must_use]
pub fn match_verified_protected_rescue(
    policy: &AdmittedAutoContainmentPolicy,
    observation: &EbpfContainmentObservation,
) -> Option<&'static ProtectedRescueEntry> {
    let observed_digest = observation.observed_binary_digest_ref.as_deref()?;
    if !is_canonical_blake3_ref(observed_digest) {
        return None;
    }
    if let Some(expected_digest) = observation.expected_binary_digest_ref.as_deref()
        && expected_digest != observed_digest
    {
        return None;
    }

    for entry in PROTECTED_RESCUE_ALLOWLIST {
        if !unit_matches(entry.unit_match, &observation.unit_name) {
            continue;
        }
        if !cgroup_matches_prefix(&observation.cgroup_path, entry.cgroup_prefix) {
            continue;
        }
        if !is_verified_immutable_store_binary(
            &observation.executable_path,
            entry.required_store_prefix,
            entry.required_store_binary_suffix,
        ) {
            continue;
        }
        let Some(pinned) = policy.pinned_rescue_digests.iter().find(|pin| pin.rescue_id == entry.rescue_id) else {
            continue;
        };
        if pinned.immutable_store_path == observation.executable_path && pinned.binary_digest_ref == observed_digest {
            return Some(entry);
        }
    }
    None
}

/// Pure `#![no_std]` eBPF auto-containment policy evaluation.
///
/// Evaluation order enforces:
/// 1. Verified [`PROTECTED_RESCUE_ALLOWLIST`] match -> unconditional
///    [`ContainmentDecision::ProtectedRescueExempt`] (ZERO quarantine/revocation).
/// 2. Partial or corrupt observation window -> [`ContainmentDecision::AuditOnlyDenial`].
/// 3. Non-`/nix/store` `execve` (including traversal attempts) or digest mismatch -> trigger.
/// 4. Missing, expired, or BPF-mutating [`ContainmentAuthorityGrant`] ->
///    [`ContainmentDecision::AuditOnlyDenial`].
/// 5. Otherwise emit [`ContainmentDecision::QuarantineAndRevoke`] with canonical `plan_ref`.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
pub fn evaluate_ebpf_containment(
    policy: &AdmittedAutoContainmentPolicy,
    authority: Option<&ContainmentAuthorityGrant>,
    observation: &EbpfContainmentObservation,
    now_tick: u64,
) -> Result<ContainmentDecision, ContainmentPolicyError> {
    validate_observation_bounds(observation)?;

    if let Some(protected) = match_verified_protected_rescue(policy, observation) {
        return Ok(ContainmentDecision::ProtectedRescueExempt {
            rescue_id: protected.rescue_id,
            critical_alert_code: protected.critical_alert_code,
            allow_readonly_forensic_capture: true,
        });
    }

    match observation.window_status {
        EbpfObservationWindowStatus::PartialLossy | EbpfObservationWindowStatus::Corrupt => {
            return Ok(ContainmentDecision::AuditOnlyDenial {
                reason: ContainmentAuditReason::PartialOrCorruptWindow,
                trigger_kind: None,
            });
        }
        EbpfObservationWindowStatus::Complete => {}
    }

    let Some(trigger_kind) = classify_anomaly(policy, observation) else {
        return Ok(ContainmentDecision::NoActionBenign);
    };

    if !policy.is_enabled {
        return Ok(ContainmentDecision::AuditOnlyDenial {
            reason: ContainmentAuditReason::PolicyDisabled,
            trigger_kind: Some(trigger_kind),
        });
    }

    if let Some(audit_reason) = check_containment_authority(authority, now_tick) {
        return Ok(ContainmentDecision::AuditOnlyDenial {
            reason: audit_reason,
            trigger_kind: Some(trigger_kind),
        });
    }

    let Some(grant) = authority else {
        return Ok(ContainmentDecision::AuditOnlyDenial {
            reason: ContainmentAuditReason::MissingContainmentAuthority,
            trigger_kind: Some(trigger_kind),
        });
    };

    let plan = build_action_plan(policy, grant, observation, trigger_kind);
    Ok(ContainmentDecision::QuarantineAndRevoke(Box::new(plan)))
}

fn validate_pinned_rescue_digests(pins: &[PinnedRescueBinaryDigest]) -> Result<(), ContainmentPolicyError> {
    let mut seen = alloc::collections::BTreeSet::new();
    for pin in pins {
        if !seen.insert(pin.rescue_id.as_str()) {
            return Err(ContainmentPolicyError::DuplicatePinnedRescueEntry);
        }
        let Some(entry) = PROTECTED_RESCUE_ALLOWLIST.iter().find(|e| e.rescue_id == pin.rescue_id) else {
            return Err(ContainmentPolicyError::InvalidPinnedRescueDigest);
        };
        if !is_canonical_blake3_ref(&pin.binary_digest_ref) {
            return Err(ContainmentPolicyError::InvalidPinnedRescueDigest);
        }
        if !is_verified_immutable_store_binary(
            &pin.immutable_store_path,
            entry.required_store_prefix,
            entry.required_store_binary_suffix,
        ) {
            return Err(ContainmentPolicyError::ProtectedRescueInvariantViolation);
        }
    }
    for required in PROTECTED_RESCUE_ALLOWLIST {
        if !seen.contains(required.rescue_id) {
            return Err(ContainmentPolicyError::MissingPinnedRescueEntry);
        }
    }
    Ok(())
}

fn removal_targets_protected_rescue(removal: &str) -> bool {
    let trimmed = removal.trim();
    if trimmed == "*" || trimmed.eq_ignore_ascii_case("all") {
        return true;
    }
    PROTECTED_RESCUE_ALLOWLIST.iter().any(|entry| {
        trimmed == entry.rescue_id
            || trimmed == entry.cgroup_prefix
            || match entry.unit_match {
                ProtectedUnitMatch::Exact(name) => trimmed == name || trimmed == name.trim_end_matches(".service"),
                ProtectedUnitMatch::Prefix(prefix) => trimmed.starts_with(prefix) || prefix.starts_with(trimmed),
            }
    })
}

fn validate_observation_bounds(obs: &EbpfContainmentObservation) -> Result<(), ContainmentPolicyError> {
    if !is_canonical_blake3_ref(&obs.window_ref)
        || obs.unit_name.is_empty()
        || (obs.unit_name.len() as u64) > MAX_CONTAINMENT_TEXT_BYTES
        || obs.cgroup_path.is_empty()
        || (obs.cgroup_path.len() as u64) > MAX_CONTAINMENT_TEXT_BYTES
        || obs.executable_path.is_empty()
        || (obs.executable_path.len() as u64) > MAX_CONTAINMENT_TEXT_BYTES
    {
        return Err(ContainmentPolicyError::InvalidObservationRef);
    }
    if (obs.active_lease_refs.len() as u64) > MAX_CONTAINMENT_REFS
        || (obs.active_session_refs.len() as u64) > MAX_CONTAINMENT_REFS
        || (obs.active_stream_refs.len() as u64) > MAX_CONTAINMENT_REFS
        || (obs.active_assertion_refs.len() as u64) > MAX_CONTAINMENT_REFS
    {
        return Err(ContainmentPolicyError::ObservationCollectionLimitExceeded);
    }
    Ok(())
}

fn classify_anomaly(
    policy: &AdmittedAutoContainmentPolicy,
    obs: &EbpfContainmentObservation,
) -> Option<EbpfContainmentTriggerKind> {
    let is_in_nix_store = is_clean_immutable_store_path(&obs.executable_path, NIX_STORE_PREFIX);
    let is_in_mantle_store =
        policy.allow_mantle_store_prefix && is_clean_immutable_store_path(&obs.executable_path, MANTLE_STORE_PREFIX);
    if !is_in_nix_store && !is_in_mantle_store {
        return Some(EbpfContainmentTriggerKind::NonStoreExecve);
    }
    if let (Some(expected), Some(observed)) =
        (obs.expected_binary_digest_ref.as_deref(), obs.observed_binary_digest_ref.as_deref())
        && (!is_canonical_blake3_ref(observed) || expected != observed)
    {
        return Some(EbpfContainmentTriggerKind::TamperedUnitDigestMismatch);
    }
    if obs.is_anomaly_flagged {
        return Some(EbpfContainmentTriggerKind::TamperedUnitDigestMismatch);
    }
    None
}

fn check_containment_authority(
    authority: Option<&ContainmentAuthorityGrant>,
    now_tick: u64,
) -> Option<ContainmentAuditReason> {
    let Some(grant) = authority else {
        return Some(ContainmentAuditReason::MissingContainmentAuthority);
    };
    if !grant.is_explicit_containment_authority || !is_canonical_blake3_ref(&grant.authority_ref) {
        return Some(ContainmentAuditReason::MissingContainmentAuthority);
    }
    if !grant.forbids_bpf_loader_mutation {
        return Some(ContainmentAuditReason::BpfLoaderMutationForbidden);
    }
    if now_tick < grant.granted_at_tick || now_tick >= grant.expires_at_tick {
        return Some(ContainmentAuditReason::ExpiredContainmentAuthority);
    }
    None
}

fn build_action_plan(
    policy: &AdmittedAutoContainmentPolicy,
    grant: &ContainmentAuthorityGrant,
    obs: &EbpfContainmentObservation,
    trigger_kind: EbpfContainmentTriggerKind,
) -> ContainmentActionPlan {
    let canonical_value = record("ebpf-auto-containment-plan-v1", vec![
        string(CONTAINMENT_ACTION_PLAN_SCHEMA),
        field_string("policy", &policy.policy_ref),
        field_string("authority", &grant.authority_ref),
        field_string("window", &obs.window_ref),
        field_string("unit", &obs.unit_name),
        field_string("cgroup", &obs.cgroup_path),
        field_string("trigger", trigger_kind.as_str()),
    ]);
    let plan_ref = canonical_hash(&canonical_value);
    ContainmentActionPlan {
        schema: CONTAINMENT_ACTION_PLAN_SCHEMA.to_string(),
        target_unit: obs.unit_name.clone(),
        target_cgroup: obs.cgroup_path.clone(),
        trigger_kind,
        authority_ref: grant.authority_ref.clone(),
        window_ref: obs.window_ref.clone(),
        revoke_lease_refs: obs.active_lease_refs.clone(),
        revoke_session_refs: obs.active_session_refs.clone(),
        fence_stream_refs: obs.active_stream_refs.clone(),
        retract_assertion_refs: obs.active_assertion_refs.clone(),
        revocation_slo_ms: policy.revocation_slo_ms,
        requires_replay_complete_capsule: true,
        forbids_bpf_loader_mutation: true,
        plan_ref,
    }
}

fn unit_matches(matcher: ProtectedUnitMatch, unit_name: &str) -> bool {
    match matcher {
        ProtectedUnitMatch::Exact(exact) => unit_name == exact,
        ProtectedUnitMatch::Prefix(prefix) => unit_name.starts_with(prefix),
    }
}

fn cgroup_matches_prefix(cgroup_path: &str, prefix: &str) -> bool {
    if cgroup_path == prefix {
        return true;
    }
    let Some(rest) = cgroup_path.strip_prefix(prefix) else {
        return false;
    };
    rest.starts_with('/')
}

fn is_verified_immutable_store_binary(path: &str, required_prefix: &str, required_suffix: &str) -> bool {
    is_clean_immutable_store_path(path, required_prefix) && path.ends_with(required_suffix)
}

fn is_clean_immutable_store_path(path: &str, required_prefix: &str) -> bool {
    let Some(rest) = path.strip_prefix(required_prefix) else {
        return false;
    };
    if rest.is_empty()
        || (path.len() as u64) > MAX_CONTAINMENT_TEXT_BYTES
        || path.contains("//")
        || path.contains('\0')
        || path.bytes().any(|b| b.is_ascii_control())
    {
        return false;
    }
    let mut has_store_entry = false;
    for segment in rest.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return false;
        }
        has_store_entry = true;
    }
    has_store_entry
}

fn is_canonical_blake3_ref(reference: &str) -> bool {
    let Some(hex) = reference.strip_prefix(BLAKE3_PREFIX) else {
        return false;
    };
    hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLICY_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
    const AUTH_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
    const WINDOW_REF: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
    const RESCUE_DIGEST: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
    const APP_DIGEST: &str = "blake3:5555555555555555555555555555555555555555555555555555555555555555";
    const TAMPERED_DIGEST: &str = "blake3:6666666666666666666666666666666666666666666666666666666666666666";

    fn sample_pinned_digests() -> Vec<PinnedRescueBinaryDigest> {
        PROTECTED_RESCUE_ALLOWLIST
            .iter()
            .map(|entry| PinnedRescueBinaryDigest {
                rescue_id: entry.rescue_id.to_string(),
                immutable_store_path: format!(
                    "/nix/store/0123456789abcdef0123456789abcdef-{}{}",
                    entry.rescue_id, entry.required_store_binary_suffix
                ),
                binary_digest_ref: RESCUE_DIGEST.to_string(),
            })
            .collect()
    }

    fn admitted_policy() -> AdmittedAutoContainmentPolicy {
        validate_auto_containment_policy_update(&AutoContainmentPolicyUpdate {
            policy_ref: POLICY_REF.to_string(),
            policy_authority_ref: AUTH_REF.to_string(),
            is_enabled: true,
            is_override_builtin_rescue_requested: false,
            requested_allowlist_removals: Vec::new(),
            pinned_rescue_digests: sample_pinned_digests(),
            allow_mantle_store_prefix: true,
            revocation_slo_ms: 100,
        })
        .expect("valid policy update admits")
    }

    fn valid_authority() -> ContainmentAuthorityGrant {
        ContainmentAuthorityGrant {
            authority_ref: AUTH_REF.to_string(),
            is_explicit_containment_authority: true,
            forbids_bpf_loader_mutation: true,
            granted_at_tick: 100,
            expires_at_tick: 1_000,
        }
    }

    // r[verify linux_ebpf_observability.continuous_auto_containment_capsule]
    #[test]
    fn non_store_execve_and_tampered_digest_emit_quarantine_plan_while_partial_or_unauth_audit_only() {
        let policy = admitted_policy();
        let auth = valid_authority();

        let non_store = EbpfContainmentObservation {
            window_ref: WINDOW_REF.to_string(),
            window_status: EbpfObservationWindowStatus::Complete,
            observed_at_tick: 200,
            unit_name: "demo-worker.service".to_string(),
            cgroup_path: "system.slice/demo-worker.service".to_string(),
            spoofable_comm: "demo-worker".to_string(),
            executable_path: "/tmp/dropper".to_string(),
            expected_binary_digest_ref: Some(APP_DIGEST.to_string()),
            observed_binary_digest_ref: Some(TAMPERED_DIGEST.to_string()),
            is_anomaly_flagged: true,
            active_lease_refs: vec!["lease-1".to_string()],
            active_session_refs: vec!["sess-1".to_string()],
            active_stream_refs: vec!["stream-1".to_string()],
            active_assertion_refs: vec!["assert-1".to_string()],
        };
        let decision = evaluate_ebpf_containment(&policy, Some(&auth), &non_store, 200).expect("eval");
        match decision {
            ContainmentDecision::QuarantineAndRevoke(plan) => {
                assert_eq!(plan.trigger_kind, EbpfContainmentTriggerKind::NonStoreExecve);
                assert!(plan.requires_replay_complete_capsule);
                assert!(plan.forbids_bpf_loader_mutation);
                assert!(plan.revocation_slo_ms <= 100);
            }
            other => panic!("expected QuarantineAndRevoke, got {other:?}"),
        }

        // Path traversal `/nix/store/../tmp/evil` MUST still classify as NonStoreExecve!
        let mut traversal = non_store.clone();
        traversal.executable_path = "/nix/store/abc/../tmp/evil".to_string();
        assert!(matches!(
            evaluate_ebpf_containment(&policy, Some(&auth), &traversal, 200).expect("eval"),
            ContainmentDecision::QuarantineAndRevoke(_)
        ));

        // Missing ContainmentAuthority MUST NOT quarantine (audit-only).
        assert_eq!(
            evaluate_ebpf_containment(&policy, None, &non_store, 200).expect("eval"),
            ContainmentDecision::AuditOnlyDenial {
                reason: ContainmentAuditReason::MissingContainmentAuthority,
                trigger_kind: Some(EbpfContainmentTriggerKind::NonStoreExecve),
            }
        );

        // Partial/lossy eBPF window MUST NOT quarantine (audit-only).
        let mut partial = non_store;
        partial.window_status = EbpfObservationWindowStatus::PartialLossy;
        assert_eq!(
            evaluate_ebpf_containment(&policy, Some(&auth), &partial, 200).expect("eval"),
            ContainmentDecision::AuditOnlyDenial {
                reason: ContainmentAuditReason::PartialOrCorruptWindow,
                trigger_kind: None,
            }
        );
    }

    // r[verify linux_ebpf_observability.protected_rescue_allowlist]
    #[test]
    fn protected_rescue_exempts_verified_store_digest_and_rejects_spoofed_comm_or_policy_strip() {
        let policy = admitted_policy();
        let auth = valid_authority();

        // 1. Genuine verified onixos-rescue-iroh at immutable /nix/store path + matching digest -> EXEMPT.
        let genuine_rescue = EbpfContainmentObservation {
            window_ref: WINDOW_REF.to_string(),
            window_status: EbpfObservationWindowStatus::Complete,
            observed_at_tick: 200,
            unit_name: "onixos-rescue-iroh.service".to_string(),
            cgroup_path: "system.slice/onixos-rescue-iroh.service".to_string(),
            spoofable_comm: "onixos-rescue-iroh".to_string(),
            executable_path: "/nix/store/0123456789abcdef0123456789abcdef-onixos-rescue-iroh/bin/onixos-rescue-iroh"
                .to_string(),
            expected_binary_digest_ref: Some(RESCUE_DIGEST.to_string()),
            observed_binary_digest_ref: Some(RESCUE_DIGEST.to_string()),
            is_anomaly_flagged: true,
            active_lease_refs: vec!["rescue-lease".to_string()],
            active_session_refs: Vec::new(),
            active_stream_refs: Vec::new(),
            active_assertion_refs: Vec::new(),
        };
        assert_eq!(
            evaluate_ebpf_containment(&policy, Some(&auth), &genuine_rescue, 200).expect("eval"),
            ContainmentDecision::ProtectedRescueExempt {
                rescue_id: "onixos-rescue-iroh",
                critical_alert_code: "protected-rescue-exempt-onixos-rescue-iroh",
                allow_readonly_forensic_capture: true,
            }
        );

        // 2. Spoofed attacker using PR_SET_NAME comm="onixos-rescue-iroh" + /tmp/onixos-rescue-iroh ->
        //    QUARANTINED!
        let mut spoofed = genuine_rescue.clone();
        spoofed.executable_path = "/tmp/onixos-rescue-iroh".to_string();
        assert!(matches!(
            evaluate_ebpf_containment(&policy, Some(&auth), &spoofed, 200).expect("eval"),
            ContainmentDecision::QuarantineAndRevoke(_)
        ));

        // 3. Tampered digest inside rescue unit -> NOT exempt, QUARANTINED!
        let mut tampered_rescue = genuine_rescue;
        tampered_rescue.observed_binary_digest_ref = Some(TAMPERED_DIGEST.to_string());
        assert!(matches!(
            evaluate_ebpf_containment(&policy, Some(&auth), &tampered_rescue, 200).expect("eval"),
            ContainmentDecision::QuarantineAndRevoke(_)
        ));

        // 4. Policy update attempting to strip onixos-rescue-iroh or override builtin allowlist -> DENY!
        let strip_attempt = AutoContainmentPolicyUpdate {
            policy_ref: POLICY_REF.to_string(),
            policy_authority_ref: AUTH_REF.to_string(),
            is_enabled: true,
            is_override_builtin_rescue_requested: false,
            requested_allowlist_removals: vec!["onixos-rescue-iroh".to_string()],
            pinned_rescue_digests: sample_pinned_digests(),
            allow_mantle_store_prefix: true,
            revocation_slo_ms: 100,
        };
        assert_eq!(
            validate_auto_containment_policy_update(&strip_attempt),
            Err(ContainmentPolicyError::ProtectedRescueInvariantViolation)
        );

        let override_attempt = AutoContainmentPolicyUpdate {
            is_override_builtin_rescue_requested: true,
            requested_allowlist_removals: Vec::new(),
            ..strip_attempt
        };
        assert_eq!(
            validate_auto_containment_policy_update(&override_attempt),
            Err(ContainmentPolicyError::ProtectedRescueInvariantViolation)
        );
    }

    // r[verify linux_ebpf_observability.protected_rescue_allowlist]
    #[hegel::test(test_cases = 100, derandomize = true, database = None)]
    fn hegel_verified_protected_rescue_entries_never_quarantine_and_spoofed_paths_never_exempt(tc: hegel::TestCase) {
        let policy = admitted_policy();
        let auth = valid_authority();
        let idx = tc
            .draw(hegel::generators::integers::<usize>().min_value(0).max_value(PROTECTED_RESCUE_ALLOWLIST.len() - 1));
        let entry = &PROTECTED_RESCUE_ALLOWLIST[idx];
        let tty_num = tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(9));
        let is_spoofed = tc.draw(hegel::generators::booleans());
        let is_anomaly_flagged = tc.draw(hegel::generators::booleans());

        let unit_name = match entry.unit_match {
            ProtectedUnitMatch::Exact(exact) => exact.to_string(),
            ProtectedUnitMatch::Prefix(prefix) => format!("{prefix}{tty_num}.service"),
        };
        let verified_path = format!(
            "/nix/store/0123456789abcdef0123456789abcdef-{}{}",
            entry.rescue_id, entry.required_store_binary_suffix
        );
        let executable_path = if is_spoofed {
            format!("/tmp/spoof-{tty_num}{}", entry.required_store_binary_suffix)
        } else {
            verified_path
        };

        let obs = EbpfContainmentObservation {
            window_ref: WINDOW_REF.to_string(),
            window_status: EbpfObservationWindowStatus::Complete,
            observed_at_tick: 250,
            unit_name,
            cgroup_path: entry.cgroup_prefix.to_string(),
            spoofable_comm: entry.rescue_id.to_string(),
            executable_path,
            expected_binary_digest_ref: Some(RESCUE_DIGEST.to_string()),
            observed_binary_digest_ref: Some(RESCUE_DIGEST.to_string()),
            is_anomaly_flagged,
            active_lease_refs: vec!["lease-x".to_string()],
            active_session_refs: Vec::new(),
            active_stream_refs: Vec::new(),
            active_assertion_refs: Vec::new(),
        };

        let decision = evaluate_ebpf_containment(&policy, Some(&auth), &obs, 250).expect("eval");
        if is_spoofed {
            assert!(matches!(decision, ContainmentDecision::QuarantineAndRevoke(_)));
        } else {
            assert!(matches!(
                decision,
                ContainmentDecision::ProtectedRescueExempt { rescue_id, .. } if rescue_id == entry.rescue_id
            ));
        }
    }
}
