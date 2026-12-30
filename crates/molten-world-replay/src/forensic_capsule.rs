//! Redacted `ReplayComplete` forensic capsule capture, deterministic verification, and
//! `molten-retention-core` GC-root pinning adapter for continuous eBPF auto-containment
//! (`Zero-Trust t11`, `t12`).
//!
//! Strictly obeys `linux_ebpf_observability.confidentiality` (zero secrets, private keys,
//! passwords, tokens, bearer credentials, or raw cmdline arguments) and delegates protected-rescue
//! checks directly to `molten_service_fsm_core::auto_containment::match_verified_protected_rescue`
//! (digest-pinned `/nix/store/...` + exact unit + boundary-checked cgroup prefix) so attackers
//! cannot evade forensic capture by naming a transient unit `getty@ttyX` or `serial-getty@x`.
//!
//! Zero inverted dependency on `molten-node-host`: pins directly into
//! `molten_retention_core::continuity_holds::ContinuityRetentionLedger` using its canonical
//! non-constructible `VerifiedRetentionAuthorityWitness`.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]

use core::fmt;

use molten_retention_core::continuity_holds::ContinuityRetentionLedger;
use molten_retention_core::continuity_holds::ContinuitySnapshotHoldRequest;
use molten_retention_core::continuity_holds::MantleCasBlobRef;
use molten_retention_core::continuity_holds::VerifiedRetentionAuthorityWitness;
use molten_service_fsm_core::auto_containment::AdmittedAutoContainmentPolicy;
use molten_service_fsm_core::auto_containment::ContainmentActionPlan;
use molten_service_fsm_core::auto_containment::EbpfContainmentObservation;
use molten_service_fsm_core::auto_containment::EbpfObservationWindowStatus;
use molten_service_fsm_core::auto_containment::MAX_CONTAINMENT_REVOCATION_SLO_MS;
use molten_service_fsm_core::auto_containment::match_verified_protected_rescue;
use preserves::IOValue;

/// Canonical schema identifier for redacted `ReplayComplete` eBPF forensic capsules.
pub const REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA: &str = "molten.forensic.replay-complete-capsule.v1";
/// Canonical Preserves record label for `ReplayComplete` forensic capsules.
pub const REPLAY_COMPLETE_FORENSIC_CAPSULE_LABEL: &str = "replay-complete-forensic-capsule-v1";
/// Confidentiality contract tag enforced on every sealed forensic capsule.
pub const EBPF_CONFIDENTIALITY_CONTRACT_REF: &str = "linux_ebpf_observability.confidentiality.v1";
/// Canonical retention class applied to pinned forensic capsules (`molten-retention-core`).
pub const FORENSIC_CAPSULE_RETENTION_CLASS: &str = "replay-snapshot";

const FORENSIC_REPLAY_BOUNDARY_LABEL: &str = "forensic-replay-boundary-v1";
const FORENSIC_CAPSULE_ARITY: usize = 13;

/// Typed fail-closed errors for `ReplayComplete` redacted forensic capsule capture and
/// verification.
#[derive(Clone, Debug, Eq, PartialEq)]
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

/// Hold-name helper matching [`pin_forensic_capsule_in_ledger`] so callers can mint a
/// `RegisterHold` [`VerifiedRetentionAuthorityWitness`] scoped to the exact sealed capsule hold
/// name.
#[must_use]
pub fn forensic_capsule_hold_name(capsule_ref: &str) -> String {
    let short_suffix = capsule_ref.strip_prefix("blake3:").unwrap_or(capsule_ref);
    let prefix_len = short_suffix.len().min(16);
    format!("forensic-capsule-{}", &short_suffix[..prefix_len])
}

/// Authority and lease parameters for [`pin_forensic_capsule_in_ledger`].
#[derive(Debug, Clone)]
pub struct ForensicCapsulePinInput {
    pub authority_witness: VerifiedRetentionAuthorityWitness,
    pub policy_refs: Vec<String>,
    pub now_tick: u64,
    pub hold_ttl_ticks: u64,
}

/// Direct `molten-retention-core` pinner registering a [`SealedForensicCapsule`] into
/// [`ContinuityRetentionLedger`] using a canonical [`VerifiedRetentionAuthorityWitness`] (zero
/// inverted dependency on `molten-node-host`).
///
/// # Errors
/// Returns [`ForensicCapsuleError::RetentionHoldPinFailed`] if digest parsing or ledger hold
/// admission fails.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl molten.world_commit.mantle_cas_gc_root_coordination]
pub fn pin_forensic_capsule_in_ledger(
    ledger: &mut ContinuityRetentionLedger,
    capsule: &SealedForensicCapsule,
    input: ForensicCapsulePinInput,
) -> Result<ForensicCapsuleRetentionPin, ForensicCapsuleError> {
    let ForensicCapsulePinInput {
        authority_witness,
        policy_refs,
        now_tick,
        hold_ttl_ticks,
    } = input;
    let hold_name = forensic_capsule_hold_name(&capsule.capsule_ref);
    let byte_len = u64::try_from(capsule.canonical_bytes.len())
        .map_err(|err| ForensicCapsuleError::RetentionHoldPinFailed(format!("capsule byte length overflow: {err}")))?;
    let capsule_blob = MantleCasBlobRef::parse(&capsule.capsule_ref, None, byte_len)
        .map_err(|err| ForensicCapsuleError::RetentionHoldPinFailed(err.to_string()))?;
    let boundary_blob = MantleCasBlobRef::parse(&capsule.replay_boundary_ref, None, 0)
        .map_err(|err| ForensicCapsuleError::RetentionHoldPinFailed(err.to_string()))?;
    let mut parsed_policies = Vec::with_capacity(policy_refs.len());
    for raw in &policy_refs {
        let parsed = MantleCasBlobRef::parse(raw, None, 0)
            .map_err(|err| ForensicCapsuleError::RetentionHoldPinFailed(err.to_string()))?;
        parsed_policies.push(parsed.blob_ref);
    }

    let owner_ref = authority_witness.actor_ref().clone();
    let evidence_refs = authority_witness.evidence_refs().to_vec();
    let expires_at_tick = now_tick.saturating_add(hold_ttl_ticks.max(1));

    let reg = ledger
        .register_hold(
            &ContinuitySnapshotHoldRequest {
                hold_name: hold_name.clone(),
                commit_ref: capsule_blob.blob_ref.clone(),
                prolly_root_ref: boundary_blob.blob_ref,
                prolly_subtree_refs: Vec::new(),
                mantle_blob_refs: vec![capsule_blob],
                retention_class: FORENSIC_CAPSULE_RETENTION_CLASS.to_owned(),
                owner_ref,
                policy_refs: parsed_policies,
                evidence_refs,
                expires_at_tick,
                authority_witness,
            },
            now_tick,
        )
        .map_err(|err| ForensicCapsuleError::RetentionHoldPinFailed(err.to_string()))?;

    Ok(ForensicCapsuleRetentionPin {
        hold_name,
        hold_ref: reg.hold_ref.into_string(),
        manifest_ref: reg.manifest_ref.into_string(),
        capsule_ref: capsule.capsule_ref.clone(),
        expires_at_tick: reg.expires_at_tick,
        is_pinned: true,
    })
}

/// Validate a [`ForensicCapsuleSealInput`], enforce redaction and digest-pinned protected-rescue
/// invariants via `molten_service_fsm_core::auto_containment::match_verified_protected_rescue`,
/// and seal a deterministic canonical Preserves `ReplayComplete` forensic capsule.
///
/// Only verified, digest-pinned protected rescue binaries are refused capture
/// (`ProtectedRescueTargetForbidden`). An attacker naming a transient unit `getty@ttyX` or
/// `serial-getty@x` without the pinned `/nix/store/...` path & digest CANNOT evade forensic
/// capture.
///
/// # Errors
/// Returns exact [`ForensicCapsuleError`] variants fail-closed on verified protected rescue
/// targets, secret/cmdline leaks, incomplete eBPF windows, BPF loader mutation, SLO violation, or
/// invalid digests.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
pub fn seal_redacted_forensic_capsule(
    input: &ForensicCapsuleSealInput<'_>,
) -> Result<SealedForensicCapsule, ForensicCapsuleError> {
    if let Some(protected) = match_verified_protected_rescue(input.policy, input.observation) {
        return Err(ForensicCapsuleError::ProtectedRescueTargetForbidden {
            rescue_id: protected.rescue_id,
        });
    }
    if input.observation.window_status != EbpfObservationWindowStatus::Complete {
        return Err(ForensicCapsuleError::IncompleteObservationWindow);
    }
    if input.mutated_bpf_loader_state || !input.plan.forbids_bpf_loader_mutation {
        return Err(ForensicCapsuleError::BpfLoaderMutationDetected);
    }
    if input.observed_revocation_ms > MAX_CONTAINMENT_REVOCATION_SLO_MS {
        return Err(ForensicCapsuleError::RevocationSloExceeded {
            observed_ms: input.observed_revocation_ms,
            limit_ms: MAX_CONTAINMENT_REVOCATION_SLO_MS,
        });
    }

    validate_ref("window_ref", &input.observation.window_ref)?;
    validate_ref("plan_ref", &input.plan.plan_ref)?;
    validate_ref("revocation_receipt_ref", input.revocation_receipt_ref)?;
    if let Some(obs) = &input.observation.observed_binary_digest_ref {
        validate_ref("observed_digest_ref", obs)?;
    }
    if let Some(exp) = &input.observation.expected_binary_digest_ref {
        validate_ref("expected_digest_ref", exp)?;
    }

    let unit = validate_redacted_field("target_unit", &input.plan.target_unit)?;
    let cgroup = validate_redacted_field("target_cgroup", &input.plan.target_cgroup)?;
    let trigger_class = input.plan.trigger_kind.as_str().to_owned();

    let replay_boundary_value = molten_preserves_shell::record(FORENSIC_REPLAY_BOUNDARY_LABEL, vec![
        molten_preserves_shell::string(REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA),
        molten_preserves_shell::string(&input.observation.window_ref),
        molten_preserves_shell::string(&input.plan.plan_ref),
        molten_preserves_shell::string(input.revocation_receipt_ref),
    ]);
    let replay_boundary_ref = molten_preserves_shell::canonical_hash(&replay_boundary_value)
        .map_err(|err| ForensicCapsuleError::MalformedCapsule(err.to_string()))?;

    let observed_str = input.observation.observed_binary_digest_ref.as_deref().unwrap_or("none");
    let expected_str = input.observation.expected_binary_digest_ref.as_deref().unwrap_or("none");

    let canonical_value = molten_preserves_shell::record(REPLAY_COMPLETE_FORENSIC_CAPSULE_LABEL, vec![
        molten_preserves_shell::string(REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA),
        molten_preserves_shell::string(&input.observation.window_ref),
        molten_preserves_shell::string(&input.plan.plan_ref),
        molten_preserves_shell::string(&unit),
        molten_preserves_shell::string(&cgroup),
        molten_preserves_shell::string(&trigger_class),
        molten_preserves_shell::string(observed_str),
        molten_preserves_shell::string(expected_str),
        molten_preserves_shell::string(input.revocation_receipt_ref),
        molten_preserves_shell::string(&replay_boundary_ref),
        molten_preserves_shell::string(EBPF_CONFIDENTIALITY_CONTRACT_REF),
        IOValue::new(false),
        molten_preserves_shell::u64_value(input.observed_revocation_ms),
    ]);
    let canonical_bytes = molten_preserves_shell::canonical_bytes(&canonical_value)
        .map_err(|err| ForensicCapsuleError::MalformedCapsule(err.to_string()))?;
    let capsule_ref = molten_preserves_shell::canonical_hash(&canonical_value)
        .map_err(|err| ForensicCapsuleError::MalformedCapsule(err.to_string()))?;

    Ok(SealedForensicCapsule {
        schema: REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA.to_owned(),
        capsule_ref,
        replay_boundary_ref,
        trigger_window_ref: input.observation.window_ref.clone(),
        plan_ref: input.plan.plan_ref.clone(),
        redacted_unit_name: unit,
        redacted_cgroup_class: cgroup,
        trigger_class,
        observed_digest_ref: input.observation.observed_binary_digest_ref.clone(),
        expected_digest_ref: input.observation.expected_binary_digest_ref.clone(),
        revocation_receipt_ref: input.revocation_receipt_ref.to_owned(),
        confidentiality_contract_ref: EBPF_CONFIDENTIALITY_CONTRACT_REF.to_owned(),
        contains_raw_secrets_or_cmdline: false,
        canonical_bytes,
        canonical_value,
    })
}

/// Seal a redacted `ReplayComplete` forensic capsule and pin it via `pin_port`.
///
/// # Errors
/// Returns exact [`ForensicCapsuleError`] variants on validation or pinning failure.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
pub fn capture_and_pin_forensic_capsule(
    input: &ForensicCapsuleSealInput<'_>,
    pin_port: &mut dyn ForensicRetentionPinPort,
    now_tick: u64,
    hold_ttl_ticks: u64,
) -> Result<PinnedReplayCompleteForensicCapsule, ForensicCapsuleError> {
    let capsule = seal_redacted_forensic_capsule(input)?;
    let retention_pin = pin_port.pin_forensic_capsule(&capsule, now_tick, hold_ttl_ticks)?;
    if !retention_pin.is_pinned {
        return Err(ForensicCapsuleError::RetentionHoldPinFailed(String::from(
            "retention pinner returned unpinned receipt",
        )));
    }
    Ok(PinnedReplayCompleteForensicCapsule { capsule, retention_pin })
}

/// Deterministically decode and verify a canonical Preserves `replay-complete-forensic-capsule-v1`
/// value, rejecting malformed records, unsupported schemas, secret markers, and SLO breaches
/// fail-closed.
///
/// # Errors
/// Returns exact [`ForensicCapsuleError`] variants on any validation violation.
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
pub fn verify_forensic_capsule_value(value: &IOValue) -> Result<SealedForensicCapsule, ForensicCapsuleError> {
    let fields = value
        .collect_simple_record(REPLAY_COMPLETE_FORENSIC_CAPSULE_LABEL, Some(FORENSIC_CAPSULE_ARITY))
        .ok_or_else(|| {
            ForensicCapsuleError::MalformedCapsule(String::from("expected 13-field forensic capsule record"))
        })?;

    let schema = read_str(&fields[0], "schema")?;
    if schema != REPLAY_COMPLETE_FORENSIC_CAPSULE_SCHEMA {
        return Err(ForensicCapsuleError::UnsupportedSchema(schema));
    }
    let window_ref = read_str(&fields[1], "window_ref")?;
    validate_ref("window_ref", &window_ref)?;
    let plan_ref = read_str(&fields[2], "plan_ref")?;
    validate_ref("plan_ref", &plan_ref)?;
    let unit = validate_redacted_field("redacted_unit_name", &read_str(&fields[3], "redacted_unit_name")?)?;
    let cgroup = validate_redacted_field("redacted_cgroup_class", &read_str(&fields[4], "redacted_cgroup_class")?)?;
    let trigger_class = read_str(&fields[5], "trigger_class")?;
    if trigger_class.is_empty() {
        return Err(ForensicCapsuleError::EmptyField("trigger_class"));
    }
    let observed_raw = read_str(&fields[6], "observed_digest_ref")?;
    let observed_digest_ref = if observed_raw == "none" {
        None
    } else {
        validate_ref("observed_digest_ref", &observed_raw)?;
        Some(observed_raw)
    };
    let expected_raw = read_str(&fields[7], "expected_digest_ref")?;
    let expected_digest_ref = if expected_raw == "none" {
        None
    } else {
        validate_ref("expected_digest_ref", &expected_raw)?;
        Some(expected_raw)
    };
    let revocation_receipt_ref = read_str(&fields[8], "revocation_receipt_ref")?;
    validate_ref("revocation_receipt_ref", &revocation_receipt_ref)?;
    let replay_boundary_ref = read_str(&fields[9], "replay_boundary_ref")?;
    validate_ref("replay_boundary_ref", &replay_boundary_ref)?;
    let confidentiality_contract_ref = read_str(&fields[10], "confidentiality_contract_ref")?;
    if confidentiality_contract_ref != EBPF_CONFIDENTIALITY_CONTRACT_REF {
        return Err(ForensicCapsuleError::UnsupportedConfidentialityContract(confidentiality_contract_ref));
    }
    let has_secrets = fields[11].as_boolean().ok_or_else(|| {
        ForensicCapsuleError::MalformedCapsule(String::from("expected bool for contains_raw_secrets_or_cmdline"))
    })?;
    if has_secrets {
        return Err(ForensicCapsuleError::SecretLeakDetected("contains_raw_secrets_or_cmdline"));
    }
    let observed_ms = fields[12].as_u64().and_then(Result::ok).ok_or_else(|| {
        ForensicCapsuleError::MalformedCapsule(String::from("expected u64 for observed_revocation_ms"))
    })?;
    if observed_ms > MAX_CONTAINMENT_REVOCATION_SLO_MS {
        return Err(ForensicCapsuleError::RevocationSloExceeded {
            observed_ms,
            limit_ms: MAX_CONTAINMENT_REVOCATION_SLO_MS,
        });
    }

    let canonical_bytes = molten_preserves_shell::canonical_bytes(value)
        .map_err(|err| ForensicCapsuleError::MalformedCapsule(err.to_string()))?;
    let capsule_ref = molten_preserves_shell::canonical_hash(value)
        .map_err(|err| ForensicCapsuleError::MalformedCapsule(err.to_string()))?;

    Ok(SealedForensicCapsule {
        schema,
        capsule_ref,
        replay_boundary_ref,
        trigger_window_ref: window_ref,
        plan_ref,
        redacted_unit_name: unit,
        redacted_cgroup_class: cgroup,
        trigger_class,
        observed_digest_ref,
        expected_digest_ref,
        revocation_receipt_ref,
        confidentiality_contract_ref,
        contains_raw_secrets_or_cmdline: false,
        canonical_bytes,
        canonical_value: value.clone(),
    })
}

fn validate_ref(field: &'static str, value: &str) -> Result<(), ForensicCapsuleError> {
    if molten_preserves_shell::validate_content_ref(value).is_err() {
        return Err(ForensicCapsuleError::InvalidDigestRef {
            field,
            value: value.to_owned(),
        });
    }
    Ok(())
}

fn validate_redacted_field(field: &'static str, raw: &str) -> Result<String, ForensicCapsuleError> {
    if raw.is_empty() {
        return Err(ForensicCapsuleError::EmptyField(field));
    }
    let lower = raw.to_ascii_lowercase();
    if lower.contains("begin private key")
        || lower.contains("password=")
        || lower.contains("secret=")
        || lower.contains("token=")
        || lower.contains("bearer ")
        || raw.contains(' ')
        || raw.contains('\n')
        || raw.contains('\r')
    {
        return Err(ForensicCapsuleError::SecretLeakDetected(field));
    }
    if !raw
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'/' | b'@' | b'\\'))
    {
        return Err(ForensicCapsuleError::SecretLeakDetected(field));
    }
    Ok(raw.to_owned())
}

fn read_str(value: &preserves::Value<IOValue>, field: &'static str) -> Result<String, ForensicCapsuleError> {
    value
        .as_string()
        .map(|s| s.as_ref().to_string())
        .ok_or_else(|| ForensicCapsuleError::MalformedCapsule(format!("expected string for {field}")))
}
