use core::fmt;

use molten_retention_core::continuity_holds::VerifiedRetentionAuthorityWitness;
use molten_service_fsm_core::auto_containment::AdmittedAutoContainmentPolicy;
use molten_service_fsm_core::auto_containment::ContainmentActionPlan;
use molten_service_fsm_core::auto_containment::EbpfContainmentObservation;
use preserves::IOValue;

/// Canonical schema identifier for redacted `ReplayComplete` eBPF forensic capsules.
pub const REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA: &str = "molten.forensic.replay-complete-capsule.v1";
/// Canonical Preserves record label for `ReplayComplete` forensic capsules.
pub const REPLAY_COMPLETE_FORENSIC_CAPSULE_LABEL: &str = "replay-complete-forensic-capsule-v1";
/// Confidentiality contract tag enforced on every sealed forensic capsule.
pub const EBPF_CONFIDENTIALITY_CONTRACT_REF: &str = "linux_ebpf_observability.confidentiality.v1";
/// Canonical retention class applied to pinned forensic capsules (`molten-retention-core`).
pub const FORENSIC_CAPSULE_RETENTION_CLASS: &str = "replay-snapshot";

/// Typed fail-closed errors for `ReplayComplete` redacted forensic capsule capture and
/// verification.
#[derive(Clone, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum ForensicCapsuleError {
    ProtectedRescueTargetForbidden { rescue_id: &'static str },
    SecretLeakDetected(&'static str),
    IncompleteObservationWindow,
    BpfLoaderMutationDetected,
    RevocationSloExceeded { observed_ms: u64, limit_ms: u64 },
    InvalidDigestRef { field: &'static str, value: String },
    EmptyField(&'static str),
    UnsupportedConfidentialityContract(String),
    RetentionHoldPinFailed(String),
    MalformedCapsule(String),
    UnsupportedSchema(String),
}

impl fmt::Display for ForensicCapsuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ProtectedRescueTargetForbidden { rescue_id } => {
                write!(f, "verified protected rescue binary `{rescue_id}` is exempt from quarantine forensic capture")
            }
            Self::SecretLeakDetected(field) => {
                write!(f, "refusing to include secret-like payload in forensic capsule field `{field}`")
            }
            Self::IncompleteObservationWindow => {
                f.write_str("refusing to seal ReplayComplete forensic capsule from incomplete eBPF window")
            }
            Self::BpfLoaderMutationDetected => {
                f.write_str("read-only eBPF boundary violated: BPF loader mutation detected")
            }
            Self::RevocationSloExceeded { observed_ms, limit_ms } => {
                write!(f, "revocation latency {observed_ms}ms exceeded <={limit_ms}ms SLO")
            }
            Self::InvalidDigestRef { field, value } => {
                write!(f, "invalid blake3 digest ref in forensic capsule field `{field}`: `{value}`")
            }
            Self::EmptyField(field) => write!(f, "forensic capsule field `{field}` must not be empty"),
            Self::UnsupportedConfidentialityContract(contract) => {
                write!(f, "unsupported confidentiality contract `{contract}`")
            }
            Self::RetentionHoldPinFailed(msg) => write!(f, "forensic capsule retention pin failed: {msg}"),
            Self::MalformedCapsule(msg) => write!(f, "malformed ReplayComplete forensic capsule: {msg}"),
            Self::UnsupportedSchema(schema) => write!(f, "unsupported forensic capsule schema `{schema}`"),
        }
    }
}

impl std::error::Error for ForensicCapsuleError {}

/// Inputs for sealing a redacted `ReplayComplete` forensic capsule from a verified
/// [`ContainmentActionPlan`] and [`EbpfContainmentObservation`].
#[derive(Clone, Debug)]
pub struct ForensicCapsuleSealInput<'a> {
    pub policy: &'a AdmittedAutoContainmentPolicy,
    pub observation: &'a EbpfContainmentObservation,
    pub plan: &'a ContainmentActionPlan,
    pub revocation_receipt_ref: &'a str,
    pub observed_revocation_ms: u64,
    pub mutated_bpf_loader_state: bool,
}

/// Receipt returned when a [`SealedForensicCapsule`] is pinned under a forensic retention hold
/// (`molten-retention-core`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ForensicCapsuleRetentionPin {
    pub hold_name: String,
    pub hold_ref: String,
    pub manifest_ref: String,
    pub capsule_ref: String,
    pub expires_at_tick: u64,
    pub is_pinned: bool,
}

/// Port pinning a sealed `ReplayComplete` forensic capsule into durable retention holds so host GC
/// sweeps cannot reclaim forensic evidence before expiry or authorized release.
pub trait ForensicRetentionPinPort {
    fn pin_forensic_capsule(
        &mut self,
        capsule: &SealedForensicCapsule,
        now_tick: u64,
        hold_ttl_ticks: u64,
    ) -> Result<ForensicCapsuleRetentionPin, ForensicCapsuleError>;
}

/// Sealed, redacted `ReplayComplete` forensic capsule record (before retention pinning).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SealedForensicCapsule {
    pub schema: String,
    pub capsule_ref: String,
    pub replay_boundary_ref: String,
    pub trigger_window_ref: String,
    pub plan_ref: String,
    pub redacted_unit_name: String,
    pub redacted_cgroup_class: String,
    pub trigger_class: String,
    pub observed_digest_ref: Option<String>,
    pub expected_digest_ref: Option<String>,
    pub revocation_receipt_ref: String,
    pub confidentiality_contract_ref: String,
    pub contains_raw_secrets_or_cmdline: bool,
    pub canonical_bytes: Vec<u8>,
    pub canonical_value: IOValue,
}

/// Sealed `ReplayComplete` forensic capsule paired with its active `molten-retention-core`
/// GC-root hold pin.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PinnedReplayCompleteForensicCapsule {
    pub capsule: SealedForensicCapsule,
    pub retention_pin: ForensicCapsuleRetentionPin,
}

/// Hold-name helper matching [`super::pin_forensic_capsule_in_ledger`] so callers can mint a
/// `RegisterHold` [`VerifiedRetentionAuthorityWitness`] scoped to the exact sealed capsule hold
/// name.
#[must_use]
pub fn forensic_capsule_hold_name(capsule_ref: &str) -> String {
    let short_suffix = capsule_ref.strip_prefix("blake3:").unwrap_or(capsule_ref);
    let prefix_len = short_suffix.len().min(16);
    format!("forensic-capsule-{}", &short_suffix[..prefix_len])
}

/// Authority and lease parameters for [`super::pin_forensic_capsule_in_ledger`].
#[derive(Debug, Clone)]
pub struct ForensicCapsulePinInput {
    pub authority_witness: VerifiedRetentionAuthorityWitness,
    pub policy_refs: Vec<String>,
    pub now_tick: u64,
    pub hold_ttl_ticks: u64,
}
