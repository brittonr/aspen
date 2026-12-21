//! Pure Aspen-owned Rising-Tide provenance receipts, generation-fenced `fabric_time` schedules,
//! fail-closed world promotion gate, and 9-repo × 6-column fleet capability matrix projection.
//!
//! This module is pure `#![no_std]` + `alloc` with zero filesystem, clock, or environment I/O.

pub const RISING_TIDE_RECEIPT_SCHEMA: &str = "aspen.rising-tide.receipt.v1";
pub const RISING_TIDE_SCHEDULE_SCHEMA: &str = "aspen.rising-tide.schedule.v1";
pub const RISING_TIDE_DURABLE_SCHEDULE_SCHEMA: &str = "aspen.durable-schedule.v1";
pub const RISING_TIDE_BREAK_GLASS_SCHEMA: &str = "aspen.rising-tide.break-glass.v1";
pub const RISING_TIDE_PROMOTION_VERDICT_SCHEMA: &str = "aspen.rising-tide.promotion-verdict.v1";
pub const RISING_TIDE_MATRIX_SCHEMA: &str = "aspen.rising-tide.matrix.v1";

pub const RISING_TIDE_RECEIPT_SIGNING_DOMAIN: &[u8] = b"aspen.rising-tide.receipt.v1\0";
pub const RISING_TIDE_RECEIPT_ID_DOMAIN: &[u8] = b"aspen.rising-tide.receipt-id.v1\0";
pub const RISING_TIDE_BREAK_GLASS_SIGNING_DOMAIN: &[u8] = b"aspen.rising-tide.break-glass.v1\0";

pub const RISING_TIDE_REPOS: [&str; 9] = [
    "OnixOS",
    "Mantle",
    "Aspen",
    "Kiln",
    "Noble",
    "ChaosControl",
    "Tile",
    "Onix-Mesh",
    "Onix-Darwin",
];

pub const ALLOWED_BREAK_GLASS_APPROVER_KINDS: [&str; 3] =
    ["iphone-secure-enclave-faceid", "yubikey-piv", "hardware-security-key"];

const BLAKE3_HEX_LEN: usize = 64;
const ED25519_PUBKEY_HEX_LEN: usize = 64;
const ED25519_SIG_HEX_LEN: usize = 128;

/// Typed errors returned by Rising-Tide validation, signing, verification, and scheduling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RisingTideError {
    InvalidSchema {
        expected: &'static str,
        actual: alloc::string::String,
    },
    EmptyField(&'static str),
    EmptyNonClaims,
    BlankNonClaim {
        index: usize,
    },
    InvalidHexDigest {
        field: &'static str,
        detail: &'static str,
    },
    InvalidSignerKeyId(alloc::string::String),
    InvalidSignature(alloc::string::String),
    EmptyTrustedKeyset,
    UntrustedSigner(alloc::string::String),
    InvalidBreakGlass(alloc::string::String),
    InvalidSchedule(alloc::string::String),
    ScheduleNotEligible {
        schedule_id: alloc::string::String,
        reason: ScheduleSkipReason,
    },
    ScheduleNotDue {
        schedule_id: alloc::string::String,
        next_due_unix_secs: u64,
        now_unix_secs: u64,
    },
    GenerationFenceOverflow {
        schedule_id: alloc::string::String,
    },
    ParseError(alloc::string::String),
}

impl core::fmt::Display for RisingTideError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidSchema { expected, actual } => {
                write!(formatter, "invalid schema: expected {expected}, got {actual}")
            }
            Self::EmptyField(field) => write!(formatter, "required field `{field}` must not be empty"),
            Self::EmptyNonClaims => formatter.write_str("`non_claims` must contain at least one explicit non-claim"),
            Self::BlankNonClaim { index } => {
                write!(formatter, "`non_claims[{index}]` must not be empty or whitespace")
            }
            Self::InvalidHexDigest { field, detail } => {
                write!(formatter, "invalid hex digest for `{field}`: {detail}")
            }
            Self::InvalidSignerKeyId(detail) => write!(formatter, "invalid signer_key_id: {detail}"),
            Self::InvalidSignature(detail) => write!(formatter, "invalid Ed25519 signature: {detail}"),
            Self::EmptyTrustedKeyset => formatter.write_str(
                "trusted_pubkeys must be non-empty (fail-closed: self-signed unpinned signers are rejected)",
            ),
            Self::UntrustedSigner(key_id) => write!(formatter, "signer_key_id `{key_id}` is not in trusted keys"),
            Self::InvalidBreakGlass(detail) => write!(formatter, "invalid hardware break-glass override: {detail}"),
            Self::InvalidSchedule(detail) => write!(formatter, "invalid schedule: {detail}"),
            Self::ScheduleNotEligible { schedule_id, reason } => {
                write!(formatter, "schedule `{schedule_id}` is not eligible on host: {reason:?}")
            }
            Self::ScheduleNotDue {
                schedule_id,
                next_due_unix_secs,
                now_unix_secs,
            } => write!(
                formatter,
                "schedule `{schedule_id}` is not due yet (next_due={next_due_unix_secs}, now={now_unix_secs})"
            ),
            Self::GenerationFenceOverflow { schedule_id } => {
                write!(formatter, "schedule `{schedule_id}` generation_fence overflow")
            }
            Self::ParseError(detail) => write!(formatter, "parse error: {detail}"),
        }
    }
}

impl core::error::Error for RisingTideError {}

/// Provenance class of a Rising-Tide verification receipt.
///
/// Anti-substitution invariant: each class represents an orthogonal verification obligation.
/// `can_satisfy` enforces exact-slot matching so unit tests or cassette replays can NEVER
/// substitute for VM, fresh physical host, or cross-host live verification, and physical host
/// checks can NEVER substitute for deterministic ChaosControl VM or cross-host live checks.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "snake_case")]
pub enum RisingTideProvenanceClass {
    LoopbackUnit,
    CassetteReplay,
    DeterministicChaosControlVm,
    FreshPhysicalHost,
    CrossHostLive,
}

impl RisingTideProvenanceClass {
    pub const ALL: [Self; 5] = [
        Self::LoopbackUnit,
        Self::CassetteReplay,
        Self::DeterministicChaosControlVm,
        Self::FreshPhysicalHost,
        Self::CrossHostLive,
    ];

    /// Strict anti-substitution check: returns `true` only when `self` satisfies `required`.
    pub fn can_satisfy(self, required: Self) -> bool {
        self == required
    }

    /// Returns whether this class is a live/VM hardware-level verification class
    /// (distinct from loopback unit tests and cassette replays).
    pub fn is_live_or_vm(self) -> bool {
        matches!(self, Self::DeterministicChaosControlVm | Self::FreshPhysicalHost | Self::CrossHostLive)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::LoopbackUnit => "loopback_unit",
            Self::CassetteReplay => "cassette_replay",
            Self::DeterministicChaosControlVm => "deterministic_chaos_control_vm",
            Self::FreshPhysicalHost => "fresh_physical_host",
            Self::CrossHostLive => "cross_host_live",
        }
    }
}

impl core::fmt::Display for RisingTideProvenanceClass {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl core::str::FromStr for RisingTideProvenanceClass {
    type Err = RisingTideError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.trim() {
            "loopback_unit" | "loopback-unit" | "LoopbackUnit" => Ok(Self::LoopbackUnit),
            "cassette_replay" | "cassette-replay" | "CassetteReplay" => Ok(Self::CassetteReplay),
            "deterministic_chaos_control_vm"
            | "deterministic-chaos-control-vm"
            | "deterministic_chaoscontrol_vm"
            | "deterministic-chaoscontrol-vm"
            | "DeterministicChaosControlVm" => Ok(Self::DeterministicChaosControlVm),
            "fresh_physical_host" | "fresh-physical-host" | "FreshPhysicalHost" => Ok(Self::FreshPhysicalHost),
            "cross_host_live" | "cross-host-live" | "CrossHostLive" => Ok(Self::CrossHostLive),
            other => Err(RisingTideError::ParseError(alloc::format!("unknown RisingTideProvenanceClass `{other}`"))),
        }
    }
}

/// Outcome recorded by a Rising-Tide verification receipt.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "snake_case")]
pub enum RisingTideStatus {
    Verified,
    Failed,
    NotApplicable,
}

impl RisingTideStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Failed => "failed",
            Self::NotApplicable => "not_applicable",
        }
    }
}

impl core::fmt::Display for RisingTideStatus {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl core::str::FromStr for RisingTideStatus {
    type Err = RisingTideError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.trim() {
            "verified" | "Verified" => Ok(Self::Verified),
            "failed" | "Failed" => Ok(Self::Failed),
            "not_applicable" | "not-applicable" | "NotApplicable" => Ok(Self::NotApplicable),
            other => Err(RisingTideError::ParseError(alloc::format!("unknown RisingTideStatus `{other}`"))),
        }
    }
}

/// Signed, content-addressed Rising-Tide verification receipt (`aspen.rising-tide.receipt.v1`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RisingTideReceipt {
    pub schema: alloc::string::String,
    pub repo: alloc::string::String,
    pub git_rev: alloc::string::String,
    pub host: alloc::string::String,
    pub arch: alloc::string::String,
    pub generation_blake3: alloc::string::String,
    pub provenance_class: RisingTideProvenanceClass,
    pub status: RisingTideStatus,
    pub profile: Option<alloc::string::String>,
    pub replay_digest_blake3: Option<alloc::string::String>,
    pub guest_image_closure_digest: Option<alloc::string::String>,
    pub non_claims: alloc::vec::Vec<alloc::string::String>,
    pub recorded_at_unix_secs: u64,
    pub fabric_logical_tick: u64,
    pub ttl_secs: u64,
    pub signer_key_id: alloc::string::String,
    pub signature_hex: alloc::string::String,
}

impl RisingTideReceipt {
    /// Deterministic, domain-separated, length-prefixed signing payload.
    ///
    /// Covers every receipt field except `signature_hex`, prefixed by
    /// `b"aspen.rising-tide.receipt.v1\0"`.
    pub fn canonical_signing_payload(&self) -> alloc::vec::Vec<u8> {
        let mut buf = alloc::vec::Vec::with_capacity(512);
        buf.extend_from_slice(RISING_TIDE_RECEIPT_SIGNING_DOMAIN);
        push_len_prefixed_str(&mut buf, &self.schema);
        push_len_prefixed_str(&mut buf, &self.repo);
        push_len_prefixed_str(&mut buf, &self.git_rev);
        push_len_prefixed_str(&mut buf, &self.host);
        push_len_prefixed_str(&mut buf, &self.arch);
        push_len_prefixed_str(&mut buf, &self.generation_blake3);
        push_len_prefixed_str(&mut buf, self.provenance_class.as_str());
        push_len_prefixed_str(&mut buf, self.status.as_str());
        push_opt_str(&mut buf, self.profile.as_deref());
        push_opt_str(&mut buf, self.replay_digest_blake3.as_deref());
        push_opt_str(&mut buf, self.guest_image_closure_digest.as_deref());
        push_str_slice(&mut buf, &self.non_claims);
        buf.extend_from_slice(&self.recorded_at_unix_secs.to_le_bytes());
        buf.extend_from_slice(&self.fabric_logical_tick.to_le_bytes());
        buf.extend_from_slice(&self.ttl_secs.to_le_bytes());
        push_len_prefixed_str(&mut buf, &self.signer_key_id);
        buf
    }

    /// Content-addressed BLAKE3 receipt identifier (64 lowercase hex chars), covering the full
    /// canonical signing payload and signature.
    pub fn receipt_blake3(&self) -> alloc::string::String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(RISING_TIDE_RECEIPT_ID_DOMAIN);
        let payload = self.canonical_signing_payload();
        hasher.update(&(payload.len() as u64).to_le_bytes());
        hasher.update(&payload);
        hasher.update(&(self.signature_hex.len() as u64).to_le_bytes());
        hasher.update(self.signature_hex.as_bytes());
        alloc::string::String::from(hasher.finalize().to_hex().as_str())
    }

    /// Validates all structural invariants (schema, non-empty fields, canonical BLAKE3 digests,
    /// and non-empty `non_claims`).
    pub fn validate_fields(&self) -> Result<(), RisingTideError> {
        if self.schema != RISING_TIDE_RECEIPT_SCHEMA {
            return Err(RisingTideError::InvalidSchema {
                expected: RISING_TIDE_RECEIPT_SCHEMA,
                actual: self.schema.clone(),
            });
        }
        require_non_empty(&self.repo, "repo")?;
        require_non_empty(&self.git_rev, "git_rev")?;
        require_non_empty(&self.host, "host")?;
        require_non_empty(&self.arch, "arch")?;
        validate_blake3_hex(&self.generation_blake3, "generation_blake3")?;
        if let Some(profile) = self.profile.as_deref() {
            require_non_empty(profile, "profile")?;
        }
        if let Some(digest) = self.replay_digest_blake3.as_deref() {
            validate_blake3_hex(digest, "replay_digest_blake3")?;
        }
        if let Some(digest) = self.guest_image_closure_digest.as_deref() {
            validate_blake3_hex(digest, "guest_image_closure_digest")?;
        }
        validate_non_claims(&self.non_claims)?;
        require_non_empty(&self.signer_key_id, "signer_key_id")?;
        Ok(())
    }

    /// Sets `signer_key_id` from `signing_key`, validates fields, and signs the canonical payload
    /// with Ed25519.
    pub fn sign_with_key(&mut self, signing_key: &ed25519_dalek::SigningKey) -> Result<(), RisingTideError> {
        self.signer_key_id = verifying_key_id(&signing_key.verifying_key());
        self.validate_fields()?;
        let payload = self.canonical_signing_payload();
        let signature = ed25519_dalek::Signer::sign(signing_key, &payload);
        self.signature_hex = encode_hex(&signature.to_bytes());
        Ok(())
    }

    /// Validates receipt fields and strictly verifies the Ed25519 signature against the public key
    /// encoded in `signer_key_id`.
    pub fn verify_signature(&self) -> Result<ed25519_dalek::VerifyingKey, RisingTideError> {
        self.validate_fields()?;
        let verifying_key = parse_verifying_key_id(&self.signer_key_id)?;
        verify_ed25519_strict(&verifying_key, &self.canonical_signing_payload(), &self.signature_hex)?;
        Ok(verifying_key)
    }

    /// Validates receipt fields, confirms `signer_key_id` matches `expected_key`, and strictly
    /// verifies the Ed25519 signature.
    pub fn verify_signature_with_key(&self, expected_key: &ed25519_dalek::VerifyingKey) -> Result<(), RisingTideError> {
        let embedded = self.verify_signature()?;
        if embedded.to_bytes() != expected_key.to_bytes() {
            return Err(RisingTideError::UntrustedSigner(self.signer_key_id.clone()));
        }
        Ok(())
    }

    /// Returns `true` when `now_unix_secs` exceeds `recorded_at_unix_secs + ttl_secs`.
    pub fn is_ttl_expired(&self, now_unix_secs: u64) -> bool {
        now_unix_secs > self.recorded_at_unix_secs.saturating_add(self.ttl_secs)
    }
}

/// Aspen-owned generation-fenced `fabric_time` verification schedule
/// (`aspen.rising-tide.schedule.v1`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RisingTideSchedule {
    pub schema: alloc::string::String,
    pub schedule_id: alloc::string::String,
    pub profile: alloc::string::String,
    pub required_verify_kvm: bool,
    pub required_arch: Option<alloc::string::String>,
    pub interval_secs: u64,
    pub generation_fence: u64,
    pub next_due_unix_secs: u64,
    pub last_claimed_by: Option<alloc::string::String>,
    pub last_receipt_blake3: Option<alloc::string::String>,
}

impl RisingTideSchedule {
    pub fn validate(&self) -> Result<(), RisingTideError> {
        if self.schema != RISING_TIDE_SCHEDULE_SCHEMA {
            return Err(RisingTideError::InvalidSchema {
                expected: RISING_TIDE_SCHEDULE_SCHEMA,
                actual: self.schema.clone(),
            });
        }
        require_non_empty(&self.schedule_id, "schedule_id")?;
        require_non_empty(&self.profile, "profile")?;
        if self.interval_secs == 0 {
            return Err(RisingTideError::InvalidSchedule(alloc::string::String::from(
                "interval_secs must be greater than zero",
            )));
        }
        if let Some(arch) = self.required_arch.as_deref() {
            require_non_empty(arch, "required_arch")?;
        }
        if let Some(receipt_ref) = self.last_receipt_blake3.as_deref() {
            validate_blake3_hex(receipt_ref, "last_receipt_blake3")?;
        }
        Ok(())
    }

    /// Bridge a [`RisingTideSchedule`] into a consensus-backed [`DurableScheduleV1`] projection
    /// (`aspen.durable-schedule.v1`) carrying explicit Raft lease fencing (`fence_term`,
    /// `fence_index = generation_fence`), catch-up policy, and capability requirements.
    pub fn to_durable_schedule_v1(
        &self,
        lease_ttl_ticks: u64,
        catch_up: RisingTideCatchUpPolicy,
        fence_term: u64,
    ) -> Result<DurableScheduleV1, RisingTideError> {
        self.validate()?;
        if lease_ttl_ticks == 0 {
            return Err(RisingTideError::InvalidSchedule(alloc::string::String::from(
                "lease_ttl_ticks must be greater than zero",
            )));
        }
        let mut required_capabilities = alloc::collections::BTreeSet::new();
        if self.required_verify_kvm {
            required_capabilities.insert(alloc::string::String::from("verify_kvm"));
        }
        if let Some(arch) = self.required_arch.as_deref() {
            required_capabilities.insert(alloc::format!("arch:{arch}"));
        }
        Ok(DurableScheduleV1 {
            schema: alloc::string::String::from(RISING_TIDE_DURABLE_SCHEDULE_SCHEMA),
            schedule_id: self.schedule_id.clone(),
            target_job: self.profile.clone(),
            every_ticks: self.interval_secs,
            next_due_tick: self.next_due_unix_secs,
            lease_ttl_ticks,
            catch_up,
            fence_term,
            fence_index: self.generation_fence,
            holder_node: self.last_claimed_by.clone(),
            last_receipt_ref: self.last_receipt_blake3.clone(),
            required_capabilities,
        })
    }

    /// Reconstruct a [`RisingTideSchedule`] from its consensus-backed [`DurableScheduleV1`] bridge
    /// projection, validating schema, capability tags, and receipt digests fail-closed.
    pub fn from_durable_schedule_v1(durable: &DurableScheduleV1) -> Result<Self, RisingTideError> {
        durable.validate()?;
        let mut required_verify_kvm = false;
        let mut required_arch = None;
        for cap in &durable.required_capabilities {
            if cap == "verify_kvm" {
                required_verify_kvm = true;
            } else if let Some(arch) = cap.strip_prefix("arch:") {
                if arch.trim().is_empty() {
                    return Err(RisingTideError::InvalidSchedule(alloc::string::String::from(
                        "durable schedule arch:<target> capability must specify a non-empty arch",
                    )));
                }
                if required_arch.is_some() {
                    return Err(RisingTideError::InvalidSchedule(alloc::string::String::from(
                        "durable schedule must declare at most one arch:<target> capability",
                    )));
                }
                required_arch = Some(alloc::string::String::from(arch));
            } else {
                return Err(RisingTideError::InvalidSchedule(alloc::format!(
                    "unrecognized durable schedule capability `{cap}` (fail-closed)"
                )));
            }
        }
        let schedule = Self {
            schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
            schedule_id: durable.schedule_id.clone(),
            profile: durable.target_job.clone(),
            required_verify_kvm,
            required_arch,
            interval_secs: durable.every_ticks,
            generation_fence: durable.fence_index,
            next_due_unix_secs: durable.next_due_tick,
            last_claimed_by: durable.holder_node.clone(),
            last_receipt_blake3: durable.last_receipt_ref.clone(),
        };
        schedule.validate()?;
        Ok(schedule)
    }
}

/// Deterministic catch-up policy for consensus-backed Rising-Tide schedules.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "snake_case")]
pub enum RisingTideCatchUpPolicy {
    SkipMissed,
    RunLatestOnce,
}

/// Schema-compatible `#![no_std]` bridge record mapping [`RisingTideSchedule`] onto Aspen's
/// consensus-backed `aspen.durable-schedule.v1` contract (`molten_fabric_time::DurableScheduleV1`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DurableScheduleV1 {
    pub schema: alloc::string::String,
    pub schedule_id: alloc::string::String,
    pub target_job: alloc::string::String,
    pub every_ticks: u64,
    pub next_due_tick: u64,
    pub lease_ttl_ticks: u64,
    pub catch_up: RisingTideCatchUpPolicy,
    pub fence_term: u64,
    pub fence_index: u64,
    pub holder_node: Option<alloc::string::String>,
    pub last_receipt_ref: Option<alloc::string::String>,
    pub required_capabilities: alloc::collections::BTreeSet<alloc::string::String>,
}

impl DurableScheduleV1 {
    pub fn validate(&self) -> Result<(), RisingTideError> {
        if self.schema != RISING_TIDE_DURABLE_SCHEDULE_SCHEMA {
            return Err(RisingTideError::InvalidSchema {
                expected: RISING_TIDE_DURABLE_SCHEDULE_SCHEMA,
                actual: self.schema.clone(),
            });
        }
        require_non_empty(&self.schedule_id, "schedule_id")?;
        require_non_empty(&self.target_job, "target_job")?;
        if self.every_ticks == 0 {
            return Err(RisingTideError::InvalidSchedule(alloc::string::String::from(
                "every_ticks must be greater than zero",
            )));
        }
        if self.lease_ttl_ticks == 0 {
            return Err(RisingTideError::InvalidSchedule(alloc::string::String::from(
                "lease_ttl_ticks must be greater than zero",
            )));
        }
        if let Some(receipt_ref) = self.last_receipt_ref.as_deref() {
            validate_blake3_hex(receipt_ref, "last_receipt_ref")?;
        }
        Ok(())
    }

    /// Evaluate whether `host_caps` satisfies all capability requirements carried on this durable
    /// schedule (`verify_kvm`, `arch:<arch>`).
    pub fn host_is_eligible(&self, host_caps: &HostCapabilityProfile, now_tick: u64) -> Result<(), RisingTideError> {
        let rt = RisingTideSchedule::from_durable_schedule_v1(self)?;
        match check_schedule_eligibility(&rt, host_caps, now_tick) {
            Ok(()) => Ok(()),
            Err((ScheduleSkipReason::NotYetDue, _)) => Err(RisingTideError::ScheduleNotDue {
                schedule_id: self.schedule_id.clone(),
                next_due_unix_secs: self.next_due_tick,
                now_unix_secs: now_tick,
            }),
            Err((ScheduleSkipReason::InvalidSchedule, detail)) => Err(RisingTideError::InvalidSchedule(detail)),
            Err((reason, _)) => Err(RisingTideError::ScheduleNotEligible {
                schedule_id: self.schedule_id.clone(),
                reason,
            }),
        }
    }
}

/// Capability profile of a fleet host evaluating Aspen `fabric_time` schedules.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostCapabilityProfile {
    pub host: alloc::string::String,
    pub arch: alloc::string::String,
    pub verify_kvm: bool,
    pub dev_kvm_present: bool,
    pub lan_ip: Option<alloc::string::String>,
    pub generation_blake3: Option<alloc::string::String>,
}

/// Reason why a schedule was skipped on a host during `evaluate_due_schedules`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleSkipReason {
    VerifyKvmDisabled,
    DevKvmAbsent,
    ArchMismatch,
    NotYetDue,
    InvalidSchedule,
}

/// A schedule skipped during `evaluate_due_schedules`, with an honest reason.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SkippedSchedule {
    pub schedule_id: alloc::string::String,
    pub profile: alloc::string::String,
    pub reason: ScheduleSkipReason,
    pub detail: alloc::string::String,
}

/// Deterministic output of `evaluate_due_schedules`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ScheduleEvaluation {
    pub host: alloc::string::String,
    pub arch: alloc::string::String,
    pub now_unix_secs: u64,
    pub due: alloc::vec::Vec<RisingTideSchedule>,
    pub skipped: alloc::vec::Vec<SkippedSchedule>,
}

/// Pure evaluation of Aspen `fabric_time` schedules against a host's capability profile.
///
/// Honestly skips `required_verify_kvm = true` schedules on hosts where `verify_kvm = false`
/// (or `/dev/kvm` is absent), enforces `required_arch`, and sorts results deterministically by
/// `schedule_id`.
pub fn evaluate_due_schedules(
    schedules: &[RisingTideSchedule],
    host_caps: &HostCapabilityProfile,
    now_unix_secs: u64,
) -> ScheduleEvaluation {
    let mut due = alloc::vec::Vec::new();
    let mut skipped = alloc::vec::Vec::new();

    for schedule in schedules {
        match check_schedule_eligibility(schedule, host_caps, now_unix_secs) {
            Ok(()) => due.push(schedule.clone()),
            Err((reason, detail)) => skipped.push(SkippedSchedule {
                schedule_id: schedule.schedule_id.clone(),
                profile: schedule.profile.clone(),
                reason,
                detail,
            }),
        }
    }

    due.sort_by(|left, right| left.schedule_id.cmp(&right.schedule_id));
    skipped.sort_by(|left, right| left.schedule_id.cmp(&right.schedule_id));

    ScheduleEvaluation {
        host: host_caps.host.clone(),
        arch: host_caps.arch.clone(),
        now_unix_secs,
        due,
        skipped,
    }
}

/// Pure generation-fenced claim transition for a due schedule.
///
/// Bumps `generation_fence` by 1, advances `next_due_unix_secs` to `now_unix_secs + interval_secs`,
/// and records `last_claimed_by = Some(host_caps.host)`.
pub fn claim_schedule_window(
    schedule: &RisingTideSchedule,
    host_caps: &HostCapabilityProfile,
    now_unix_secs: u64,
) -> Result<RisingTideSchedule, RisingTideError> {
    if let Err((reason, detail)) = check_schedule_eligibility(schedule, host_caps, now_unix_secs) {
        return match reason {
            ScheduleSkipReason::NotYetDue => Err(RisingTideError::ScheduleNotDue {
                schedule_id: schedule.schedule_id.clone(),
                next_due_unix_secs: schedule.next_due_unix_secs,
                now_unix_secs,
            }),
            ScheduleSkipReason::InvalidSchedule => Err(RisingTideError::InvalidSchedule(detail)),
            other => Err(RisingTideError::ScheduleNotEligible {
                schedule_id: schedule.schedule_id.clone(),
                reason: other,
            }),
        };
    }

    let next_fence =
        schedule.generation_fence.checked_add(1).ok_or_else(|| RisingTideError::GenerationFenceOverflow {
            schedule_id: schedule.schedule_id.clone(),
        })?;
    let mut claimed = schedule.clone();
    claimed.generation_fence = next_fence;
    claimed.next_due_unix_secs = now_unix_secs.saturating_add(schedule.interval_secs);
    claimed.last_claimed_by = Some(host_caps.host.clone());
    Ok(claimed)
}

fn check_schedule_eligibility(
    schedule: &RisingTideSchedule,
    host_caps: &HostCapabilityProfile,
    now_unix_secs: u64,
) -> Result<(), (ScheduleSkipReason, alloc::string::String)> {
    if let Err(error) = schedule.validate() {
        return Err((ScheduleSkipReason::InvalidSchedule, alloc::format!("{error}")));
    }
    if host_caps.host.trim().is_empty() || host_caps.arch.trim().is_empty() {
        return Err((
            ScheduleSkipReason::InvalidSchedule,
            alloc::string::String::from("host capability profile requires non-empty host and arch"),
        ));
    }
    if schedule.required_verify_kvm {
        if !host_caps.verify_kvm {
            return Err((
                ScheduleSkipReason::VerifyKvmDisabled,
                alloc::format!(
                    "host `{}` has verify_kvm=false; cannot claim KVM schedule `{}`",
                    host_caps.host,
                    schedule.schedule_id
                ),
            ));
        }
        if !host_caps.dev_kvm_present {
            return Err((
                ScheduleSkipReason::DevKvmAbsent,
                alloc::format!(
                    "host `{}` lacks /dev/kvm; cannot claim KVM schedule `{}`",
                    host_caps.host,
                    schedule.schedule_id
                ),
            ));
        }
    }
    if let Some(required_arch) = schedule.required_arch.as_deref()
        && required_arch != host_caps.arch
    {
        return Err((
            ScheduleSkipReason::ArchMismatch,
            alloc::format!(
                "schedule `{}` requires arch `{required_arch}`, host `{}` is `{}`",
                schedule.schedule_id,
                host_caps.host,
                host_caps.arch
            ),
        ));
    }
    if now_unix_secs < schedule.next_due_unix_secs {
        return Err((
            ScheduleSkipReason::NotYetDue,
            alloc::format!(
                "schedule `{}` next due at {}, now={now_unix_secs}",
                schedule.schedule_id,
                schedule.next_due_unix_secs
            ),
        ));
    }
    Ok(())
}

/// Hardware-backed emergency override for world promotion (`aspen.rising-tide.break-glass.v1`).
///
/// Only admitted when signed with a valid Ed25519 signature, bound to the exact candidate
/// generation, carrying non-empty `non_claims`, unexpired, and declaring an allowed hardware
/// `approver_kind` (such as `iphone-secure-enclave-faceid` or `yubikey-piv`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HardwareBreakGlass {
    pub schema: alloc::string::String,
    pub candidate_generation_blake3: alloc::string::String,
    pub approver_kind: alloc::string::String,
    pub reason: alloc::string::String,
    pub non_claims: alloc::vec::Vec<alloc::string::String>,
    pub issued_at_unix_secs: u64,
    pub expires_at_unix_secs: u64,
    pub signer_key_id: alloc::string::String,
    pub signature_hex: alloc::string::String,
}

impl HardwareBreakGlass {
    /// Deterministic, domain-separated, length-prefixed signing payload for hardware break-glass.
    pub fn canonical_signing_payload(&self) -> alloc::vec::Vec<u8> {
        let mut buf = alloc::vec::Vec::with_capacity(256);
        buf.extend_from_slice(RISING_TIDE_BREAK_GLASS_SIGNING_DOMAIN);
        push_len_prefixed_str(&mut buf, &self.schema);
        push_len_prefixed_str(&mut buf, &self.candidate_generation_blake3);
        push_len_prefixed_str(&mut buf, &self.approver_kind);
        push_len_prefixed_str(&mut buf, &self.reason);
        push_str_slice(&mut buf, &self.non_claims);
        buf.extend_from_slice(&self.issued_at_unix_secs.to_le_bytes());
        buf.extend_from_slice(&self.expires_at_unix_secs.to_le_bytes());
        push_len_prefixed_str(&mut buf, &self.signer_key_id);
        buf
    }

    pub fn validate_fields(&self) -> Result<(), RisingTideError> {
        if self.schema != RISING_TIDE_BREAK_GLASS_SCHEMA {
            return Err(RisingTideError::InvalidSchema {
                expected: RISING_TIDE_BREAK_GLASS_SCHEMA,
                actual: self.schema.clone(),
            });
        }
        validate_blake3_hex(&self.candidate_generation_blake3, "candidate_generation_blake3")?;
        if !ALLOWED_BREAK_GLASS_APPROVER_KINDS.contains(&self.approver_kind.as_str()) {
            return Err(RisingTideError::InvalidBreakGlass(alloc::format!(
                "unsupported approver_kind `{}` (allowed: {})",
                self.approver_kind,
                ALLOWED_BREAK_GLASS_APPROVER_KINDS.join(", ")
            )));
        }
        require_non_empty(&self.reason, "reason")?;
        validate_non_claims(&self.non_claims)?;
        if self.expires_at_unix_secs < self.issued_at_unix_secs {
            return Err(RisingTideError::InvalidBreakGlass(alloc::string::String::from(
                "expires_at_unix_secs must be >= issued_at_unix_secs",
            )));
        }
        require_non_empty(&self.signer_key_id, "signer_key_id")?;
        Ok(())
    }

    pub fn sign_with_key(&mut self, signing_key: &ed25519_dalek::SigningKey) -> Result<(), RisingTideError> {
        self.signer_key_id = verifying_key_id(&signing_key.verifying_key());
        self.validate_fields()?;
        let payload = self.canonical_signing_payload();
        let signature = ed25519_dalek::Signer::sign(signing_key, &payload);
        self.signature_hex = encode_hex(&signature.to_bytes());
        Ok(())
    }

    pub fn verify(
        &self,
        expected_candidate_gen: &str,
        now_unix_secs: u64,
        trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
    ) -> Result<ed25519_dalek::VerifyingKey, RisingTideError> {
        if trusted_pubkeys.is_empty() {
            return Err(RisingTideError::EmptyTrustedKeyset);
        }
        self.validate_fields()?;
        if self.candidate_generation_blake3 != expected_candidate_gen {
            return Err(RisingTideError::InvalidBreakGlass(alloc::format!(
                "break-glass candidate_generation_blake3 `{}` does not match `{expected_candidate_gen}`",
                self.candidate_generation_blake3
            )));
        }
        if now_unix_secs < self.issued_at_unix_secs {
            return Err(RisingTideError::InvalidBreakGlass(alloc::format!(
                "break-glass token is not yet valid: issued_at={} > now={now_unix_secs}",
                self.issued_at_unix_secs
            )));
        }
        if now_unix_secs > self.expires_at_unix_secs {
            return Err(RisingTideError::InvalidBreakGlass(alloc::format!(
                "break-glass token expired at {} (now={now_unix_secs})",
                self.expires_at_unix_secs
            )));
        }
        let key = parse_verifying_key_id(&self.signer_key_id)?;
        if !is_key_trusted(&key, trusted_pubkeys) {
            return Err(RisingTideError::UntrustedSigner(self.signer_key_id.clone()));
        }
        verify_ed25519_strict(&key, &self.canonical_signing_payload(), &self.signature_hex)?;
        Ok(key)
    }
}

/// Final outcome of the Rising-Tide world promotion gate.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "snake_case")]
pub enum PromotionDecision {
    Allow,
    AllowWithBreakGlass,
    Deny,
}

/// Why an individual receipt could not be admitted for promotion or matrix verification.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "snake_case")]
pub enum ReceiptRejectionReason {
    InvalidFields,
    EmptyNonClaims,
    InvalidSignature,
    UntrustedSigner,
    TamperedContentHash,
    GenerationMismatch,
    GitRevMismatch,
    UnexpectedRepo,
    TtlExpired,
    StatusNotVerified,
    ProvenanceSubstitution,
}

/// Audit record of a receipt rejected during promotion or matrix evaluation.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RejectedReceipt {
    pub receipt_blake3: alloc::string::String,
    pub repo: alloc::string::String,
    pub host: alloc::string::String,
    pub provenance_class: RisingTideProvenanceClass,
    pub reason: ReceiptRejectionReason,
    pub detail: alloc::string::String,
}

/// Fail-closed verdict returned by `evaluate_world_promotion`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RisingTidePromotionVerdict {
    pub schema: alloc::string::String,
    pub allowed: bool,
    pub decision: PromotionDecision,
    pub candidate_generation_blake3: alloc::string::String,
    pub evaluated_at_unix_secs: u64,
    pub required_classes: alloc::vec::Vec<RisingTideProvenanceClass>,
    pub satisfied_classes:
        alloc::collections::BTreeMap<RisingTideProvenanceClass, alloc::vec::Vec<alloc::string::String>>,
    pub missing_classes: alloc::vec::Vec<RisingTideProvenanceClass>,
    pub uncovered_repos: alloc::vec::Vec<alloc::string::String>,
    pub rejected_receipts: alloc::vec::Vec<RejectedReceipt>,
    pub reasons: alloc::vec::Vec<alloc::string::String>,
    pub break_glass_used: bool,
    pub break_glass_approver_kind: Option<alloc::string::String>,
    pub break_glass_non_claims: alloc::vec::Vec<alloc::string::String>,
}

/// Fail-closed evaluation of whether a candidate world generation may be promoted.
///
/// Rejects:
/// - empty `trusted_pubkeys` (fail-closed: operator-pinned trust roots are mandatory)
/// - malformed `candidate_gen` or empty `required_classes`
/// - missing required provenance classes
/// - provenance substitution attempts (e.g., `LoopbackUnit` or `CassetteReplay` for VM/physical)
/// - stale receipts (`generation_blake3` mismatch, `git_rev` mismatch, or TTL expiry)
/// - empty `non_claims`
/// - `status != Verified` (including `Failed` and `NotApplicable`)
/// - invalid or untrusted Ed25519 signatures
///
/// Permits `hardware_break_glass` ONLY with a valid Ed25519 signature from `trusted_pubkeys`,
/// matching candidate generation, non-empty `non_claims`, unexpired window, and allowed hardware
/// `approver_kind`.
pub fn evaluate_world_promotion(
    candidate_gen: &str,
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    required_classes: &[RisingTideProvenanceClass],
    receipts: &[RisingTideReceipt],
    now_unix_secs: u64,
    hardware_break_glass: Option<HardwareBreakGlass>,
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
) -> RisingTidePromotionVerdict {
    evaluate_world_promotion_with_trusted_keys(
        candidate_gen,
        expected_repo_revs,
        required_classes,
        receipts,
        now_unix_secs,
        hardware_break_glass,
        trusted_pubkeys,
    )
}

/// Same fail-closed promotion gate as [`evaluate_world_promotion`], requiring a non-empty
/// `trusted_pubkeys` trust-root set.
pub fn evaluate_world_promotion_with_trusted_keys(
    candidate_gen: &str,
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    required_classes: &[RisingTideProvenanceClass],
    receipts: &[RisingTideReceipt],
    now_unix_secs: u64,
    hardware_break_glass: Option<HardwareBreakGlass>,
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
) -> RisingTidePromotionVerdict {
    let dedup_required = dedup_classes(required_classes);
    let mut verdict = RisingTidePromotionVerdict {
        schema: alloc::string::String::from(RISING_TIDE_PROMOTION_VERDICT_SCHEMA),
        allowed: false,
        decision: PromotionDecision::Deny,
        candidate_generation_blake3: alloc::string::String::from(candidate_gen),
        evaluated_at_unix_secs: now_unix_secs,
        required_classes: dedup_required.clone(),
        satisfied_classes: alloc::collections::BTreeMap::new(),
        missing_classes: dedup_required.clone(),
        uncovered_repos: expected_repo_revs.keys().cloned().collect(),
        rejected_receipts: alloc::vec::Vec::new(),
        reasons: alloc::vec::Vec::new(),
        break_glass_used: false,
        break_glass_approver_kind: None,
        break_glass_non_claims: alloc::vec::Vec::new(),
    };

    if trusted_pubkeys.is_empty() {
        verdict.reasons.push(alloc::format!("{}", RisingTideError::EmptyTrustedKeyset));
        return verdict;
    }

    if let Err(error) = validate_blake3_hex(candidate_gen, "candidate_gen") {
        verdict.reasons.push(alloc::format!("{error}"));
        return verdict;
    }
    if dedup_required.is_empty() {
        verdict.reasons.push(alloc::string::String::from("no required provenance classes specified"));
        return verdict;
    }

    let latest_by_slot = select_latest_promotion_slots(
        receipts,
        candidate_gen,
        expected_repo_revs,
        now_unix_secs,
        trusted_pubkeys,
        &mut verdict.rejected_receipts,
    );

    let (covered_repos, failed_required_classes) = apply_promotion_slots(
        &latest_by_slot,
        &dedup_required,
        &mut verdict.satisfied_classes,
        &mut verdict.rejected_receipts,
    );

    for failed_class in &failed_required_classes {
        verdict.satisfied_classes.remove(failed_class);
    }

    for refs in verdict.satisfied_classes.values_mut() {
        refs.sort();
    }

    verdict.missing_classes = dedup_required
        .iter()
        .copied()
        .filter(|class| !verdict.satisfied_classes.contains_key(class))
        .collect();

    verdict.uncovered_repos =
        expected_repo_revs.keys().filter(|repo| !covered_repos.contains(*repo)).cloned().collect();

    if verdict.missing_classes.is_empty() && verdict.uncovered_repos.is_empty() && failed_required_classes.is_empty() {
        verdict.allowed = true;
        verdict.decision = PromotionDecision::Allow;
        verdict
            .reasons
            .push(alloc::string::String::from("all required provenance classes and expected repo revisions verified"));
        return verdict;
    }

    for failed_class in &failed_required_classes {
        verdict.reasons.push(alloc::format!(
            "required provenance class `{}` has an active failed latest receipt",
            failed_class.as_str()
        ));
    }
    for missing in &verdict.missing_classes {
        verdict.reasons.push(alloc::format!("missing verified provenance class `{}`", missing.as_str()));
    }
    for repo in &verdict.uncovered_repos {
        verdict
            .reasons
            .push(alloc::format!("expected repo `{repo}` has no verified fresh receipt matching required classes"));
    }

    if let Some(break_glass) = hardware_break_glass {
        match break_glass.verify(candidate_gen, now_unix_secs, trusted_pubkeys) {
            Ok(_) => {
                verdict.allowed = true;
                verdict.decision = PromotionDecision::AllowWithBreakGlass;
                verdict.break_glass_used = true;
                verdict.break_glass_approver_kind = Some(break_glass.approver_kind);
                verdict.break_glass_non_claims = break_glass.non_claims;
                verdict.reasons.push(alloc::format!(
                    "allowed via verified hardware break-glass ({})",
                    verdict.break_glass_approver_kind.as_deref().unwrap_or("unknown")
                ));
            }
            Err(error) => {
                verdict.reasons.push(alloc::format!("hardware break-glass rejected: {error}"));
            }
        }
    }

    verdict
}

type PromotionSlotMap<'a> = alloc::collections::BTreeMap<
    (&'a str, RisingTideProvenanceClass, &'a str),
    (alloc::string::String, &'a RisingTideReceipt),
>;

fn select_latest_promotion_slots<'a>(
    receipts: &'a [RisingTideReceipt],
    candidate_gen: &str,
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    now_unix_secs: u64,
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
    rejected_out: &mut alloc::vec::Vec<RejectedReceipt>,
) -> PromotionSlotMap<'a> {
    let mut latest_by_slot: PromotionSlotMap<'a> = alloc::collections::BTreeMap::new();
    for receipt in receipts {
        match check_receipt_freshness_for_promotion(
            receipt,
            candidate_gen,
            expected_repo_revs,
            now_unix_secs,
            trusted_pubkeys,
        ) {
            Ok(receipt_id) => {
                let slot_key = (receipt.repo.as_str(), receipt.provenance_class, receipt.host.as_str());
                let candidate_order = (receipt.recorded_at_unix_secs, receipt.fabric_logical_tick, receipt_id.as_str());
                let should_replace = match latest_by_slot.get(&slot_key) {
                    None => true,
                    Some((existing_id, existing)) => {
                        let existing_order =
                            (existing.recorded_at_unix_secs, existing.fabric_logical_tick, existing_id.as_str());
                        candidate_order > existing_order
                    }
                };
                if should_replace {
                    latest_by_slot.insert(slot_key, (receipt_id, receipt));
                }
            }
            Err(rejected) => rejected_out.push(rejected),
        }
    }
    latest_by_slot
}

fn apply_promotion_slots(
    latest_by_slot: &PromotionSlotMap<'_>,
    required_classes: &[RisingTideProvenanceClass],
    satisfied_classes: &mut alloc::collections::BTreeMap<
        RisingTideProvenanceClass,
        alloc::vec::Vec<alloc::string::String>,
    >,
    rejected_out: &mut alloc::vec::Vec<RejectedReceipt>,
) -> (
    alloc::collections::BTreeSet<alloc::string::String>,
    alloc::collections::BTreeSet<RisingTideProvenanceClass>,
) {
    let mut covered_repos = alloc::collections::BTreeSet::new();
    let mut failed_required_classes = alloc::collections::BTreeSet::new();
    for (receipt_id, receipt) in latest_by_slot.values() {
        let matched: alloc::vec::Vec<RisingTideProvenanceClass> = required_classes
            .iter()
            .copied()
            .filter(|required| receipt.provenance_class.can_satisfy(*required))
            .collect();
        if matched.is_empty() {
            rejected_out.push(RejectedReceipt {
                receipt_blake3: receipt_id.clone(),
                repo: receipt.repo.clone(),
                host: receipt.host.clone(),
                provenance_class: receipt.provenance_class,
                reason: ReceiptRejectionReason::ProvenanceSubstitution,
                detail: alloc::format!(
                    "provenance class `{}` cannot satisfy any required class",
                    receipt.provenance_class.as_str()
                ),
            });
            continue;
        }
        match receipt.status {
            RisingTideStatus::Verified => {
                covered_repos.insert(receipt.repo.clone());
                for class in matched {
                    let entry = satisfied_classes.entry(class).or_default();
                    if !entry.contains(receipt_id) {
                        entry.push(receipt_id.clone());
                    }
                }
            }
            RisingTideStatus::Failed => {
                for class in matched {
                    failed_required_classes.insert(class);
                }
                rejected_out.push(RejectedReceipt {
                    receipt_blake3: receipt_id.clone(),
                    repo: receipt.repo.clone(),
                    host: receipt.host.clone(),
                    provenance_class: receipt.provenance_class,
                    reason: ReceiptRejectionReason::StatusNotVerified,
                    detail: alloc::format!(
                        "latest receipt for ({}, {}, {}) has status `failed`; blocks promotion",
                        receipt.repo,
                        receipt.provenance_class.as_str(),
                        receipt.host
                    ),
                });
            }
            RisingTideStatus::NotApplicable => {
                rejected_out.push(RejectedReceipt {
                    receipt_blake3: receipt_id.clone(),
                    repo: receipt.repo.clone(),
                    host: receipt.host.clone(),
                    provenance_class: receipt.provenance_class,
                    reason: ReceiptRejectionReason::StatusNotVerified,
                    detail: alloc::string::String::from(
                        "receipt status is `not_applicable`; only `verified` satisfies world promotion",
                    ),
                });
            }
        }
    }
    (covered_repos, failed_required_classes)
}

fn check_receipt_freshness_for_promotion(
    receipt: &RisingTideReceipt,
    candidate_gen: &str,
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    now_unix_secs: u64,
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
) -> Result<alloc::string::String, RejectedReceipt> {
    let receipt_id = receipt.receipt_blake3();
    let reject = |reason: ReceiptRejectionReason, detail: alloc::string::String| RejectedReceipt {
        receipt_blake3: receipt_id.clone(),
        repo: receipt.repo.clone(),
        host: receipt.host.clone(),
        provenance_class: receipt.provenance_class,
        reason,
        detail,
    };

    if let Err(error) = verify_receipt_integrity_and_trust(receipt, trusted_pubkeys) {
        let reason = map_integrity_error(&error);
        return Err(reject(reason, alloc::format!("{error}")));
    }
    if receipt.generation_blake3 != candidate_gen {
        return Err(reject(
            ReceiptRejectionReason::GenerationMismatch,
            alloc::format!("receipt generation `{}` != candidate `{candidate_gen}`", receipt.generation_blake3),
        ));
    }
    if !expected_repo_revs.is_empty() {
        match expected_repo_revs.get(&receipt.repo) {
            None => {
                return Err(reject(
                    ReceiptRejectionReason::UnexpectedRepo,
                    alloc::format!("repo `{}` is not in expected_repo_revs", receipt.repo),
                ));
            }
            Some(expected_rev) if expected_rev != &receipt.git_rev => {
                return Err(reject(
                    ReceiptRejectionReason::GitRevMismatch,
                    alloc::format!(
                        "repo `{}` git_rev `{}` != expected `{expected_rev}`",
                        receipt.repo,
                        receipt.git_rev
                    ),
                ));
            }
            Some(_) => {}
        }
    }
    if receipt.is_ttl_expired(now_unix_secs) {
        return Err(reject(
            ReceiptRejectionReason::TtlExpired,
            alloc::format!(
                "receipt expired at {} (now={now_unix_secs})",
                receipt.recorded_at_unix_secs.saturating_add(receipt.ttl_secs)
            ),
        ));
    }

    Ok(receipt_id)
}

/// The 6 deterministic columns of the Rising-Tide fleet capability matrix.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "snake_case")]
pub enum MatrixColumn {
    LoopbackUnit,
    CassetteReplay,
    DeterministicChaosControlVm,
    FreshPhysicalHost,
    CrossHostLive,
    WorldPromotion,
}

impl MatrixColumn {
    pub const ALL: [Self; 6] = [
        Self::LoopbackUnit,
        Self::CassetteReplay,
        Self::DeterministicChaosControlVm,
        Self::FreshPhysicalHost,
        Self::CrossHostLive,
        Self::WorldPromotion,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::LoopbackUnit => "loopback_unit",
            Self::CassetteReplay => "cassette_replay",
            Self::DeterministicChaosControlVm => "deterministic_chaos_control_vm",
            Self::FreshPhysicalHost => "fresh_physical_host",
            Self::CrossHostLive => "cross_host_live",
            Self::WorldPromotion => "world_promotion",
        }
    }

    pub fn from_provenance(class: RisingTideProvenanceClass) -> Self {
        match class {
            RisingTideProvenanceClass::LoopbackUnit => Self::LoopbackUnit,
            RisingTideProvenanceClass::CassetteReplay => Self::CassetteReplay,
            RisingTideProvenanceClass::DeterministicChaosControlVm => Self::DeterministicChaosControlVm,
            RisingTideProvenanceClass::FreshPhysicalHost => Self::FreshPhysicalHost,
            RisingTideProvenanceClass::CrossHostLive => Self::CrossHostLive,
        }
    }
}

/// Cell state in the projected 9-repo × 6-column fleet capability matrix.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "snake_case")]
pub enum MatrixCellState {
    Verified,
    Stale,
    NotRecorded,
    NotApplicable,
}

impl MatrixCellState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Stale => "stale",
            Self::NotRecorded => "not_recorded",
            Self::NotApplicable => "not_applicable",
        }
    }
}

/// One cell of the projected 9-repo × 6-column fleet capability matrix.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MatrixCell {
    pub state: MatrixCellState,
    pub receipt_blake3_refs: alloc::vec::Vec<alloc::string::String>,
    pub hosts: alloc::vec::Vec<alloc::string::String>,
    pub non_claims: alloc::vec::Vec<alloc::string::String>,
    pub stale_reasons: alloc::vec::Vec<alloc::string::String>,
}

/// One repository row in the projected 9-repo × 6-column fleet capability matrix.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RepoCapabilityRow {
    pub repo: alloc::string::String,
    pub expected_git_rev: Option<alloc::string::String>,
    pub cells: alloc::collections::BTreeMap<MatrixColumn, MatrixCell>,
}

/// Deterministic 9-repo × 6-column Rising-Tide fleet capability matrix.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FleetCapabilityMatrix {
    pub schema: alloc::string::String,
    pub evaluated_at_unix_secs: u64,
    pub columns: alloc::vec::Vec<MatrixColumn>,
    pub rows: alloc::vec::Vec<RepoCapabilityRow>,
    pub rejected_receipts: alloc::vec::Vec<RejectedReceipt>,
    pub unmapped_receipt_blake3s: alloc::vec::Vec<alloc::string::String>,
}

/// Projects signed Rising-Tide receipts into the deterministic 9-repo × 6-column fleet capability
/// matrix (`OnixOS`, `Mantle`, `Aspen`, `Kiln`, `Noble`, `ChaosControl`, `Tile`, `Onix-Mesh`,
/// `Onix-Darwin`), requiring a non-empty `trusted_pubkeys` trust-root allowlist.
pub fn project_fleet_capability_matrix(
    receipts: &[RisingTideReceipt],
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    expected_host_gens: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    now_unix_secs: u64,
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
) -> FleetCapabilityMatrix {
    project_fleet_capability_matrix_with_trusted_keys(
        receipts,
        expected_repo_revs,
        expected_host_gens,
        now_unix_secs,
        trusted_pubkeys,
    )
}

/// Same projection as [`project_fleet_capability_matrix`], requiring signer key membership in a
/// non-empty `trusted_pubkeys` trust-root set.
pub fn project_fleet_capability_matrix_with_trusted_keys(
    receipts: &[RisingTideReceipt],
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    expected_host_gens: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    now_unix_secs: u64,
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
) -> FleetCapabilityMatrix {
    let mut rejected_receipts = alloc::vec::Vec::new();
    let mut unmapped_receipt_blake3s = alloc::vec::Vec::new();

    // Keep latest valid receipt per (repo, provenance_class, host) ordered by
    // (recorded_at_unix_secs, fabric_logical_tick, receipt_blake3).
    let mut latest_by_slot: alloc::collections::BTreeMap<
        (&str, RisingTideProvenanceClass, alloc::string::String),
        (alloc::string::String, &RisingTideReceipt),
    > = alloc::collections::BTreeMap::new();

    for receipt in receipts {
        let receipt_id = receipt.receipt_blake3();
        if let Err(error) = verify_receipt_integrity_and_trust(receipt, trusted_pubkeys) {
            rejected_receipts.push(RejectedReceipt {
                receipt_blake3: receipt_id,
                repo: receipt.repo.clone(),
                host: receipt.host.clone(),
                provenance_class: receipt.provenance_class,
                reason: map_integrity_error(&error),
                detail: alloc::format!("{error}"),
            });
            continue;
        }
        let Some(canonical_repo) = RISING_TIDE_REPOS.iter().copied().find(|repo| *repo == receipt.repo.as_str()) else {
            unmapped_receipt_blake3s.push(receipt_id);
            continue;
        };
        let key = (canonical_repo, receipt.provenance_class, receipt.host.clone());
        let candidate_order = (receipt.recorded_at_unix_secs, receipt.fabric_logical_tick, receipt_id.as_str());
        let replace = match latest_by_slot.get(&key) {
            None => true,
            Some((existing_id, existing)) => {
                let existing_order =
                    (existing.recorded_at_unix_secs, existing.fabric_logical_tick, existing_id.as_str());
                candidate_order > existing_order
            }
        };
        if replace {
            latest_by_slot.insert(key, (receipt_id, receipt));
        }
    }

    unmapped_receipt_blake3s.sort();

    let mut rows = alloc::vec::Vec::with_capacity(RISING_TIDE_REPOS.len());
    for repo in RISING_TIDE_REPOS {
        let mut cells = alloc::collections::BTreeMap::new();
        for class in RisingTideProvenanceClass::ALL {
            let matching: alloc::vec::Vec<(&str, &RisingTideReceipt)> = latest_by_slot
                .iter()
                .filter(|((slot_repo, slot_class, _), _)| *slot_repo == repo && *slot_class == class)
                .map(|(_, (id, receipt))| (id.as_str(), *receipt))
                .collect();
            let cell = build_provenance_cell(&matching, expected_repo_revs, expected_host_gens, now_unix_secs);
            cells.insert(MatrixColumn::from_provenance(class), cell);
        }
        let promotion_cell = build_world_promotion_cell(&cells);
        cells.insert(MatrixColumn::WorldPromotion, promotion_cell);

        rows.push(RepoCapabilityRow {
            repo: alloc::string::String::from(repo),
            expected_git_rev: expected_repo_revs.get(repo).cloned(),
            cells,
        });
    }

    FleetCapabilityMatrix {
        schema: alloc::string::String::from(RISING_TIDE_MATRIX_SCHEMA),
        evaluated_at_unix_secs: now_unix_secs,
        columns: alloc::vec::Vec::from(MatrixColumn::ALL),
        rows,
        rejected_receipts,
        unmapped_receipt_blake3s,
    }
}

fn build_provenance_cell(
    entries: &[(&str, &RisingTideReceipt)],
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    expected_host_gens: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    now_unix_secs: u64,
) -> MatrixCell {
    if entries.is_empty() {
        return MatrixCell {
            state: MatrixCellState::NotRecorded,
            receipt_blake3_refs: alloc::vec::Vec::new(),
            hosts: alloc::vec::Vec::new(),
            non_claims: alloc::vec::Vec::new(),
            stale_reasons: alloc::vec::Vec::new(),
        };
    }

    let mut fresh_verified = alloc::vec::Vec::new();
    let mut fresh_na = alloc::vec::Vec::new();
    let mut stale_entries = alloc::vec::Vec::new();
    let mut stale_reasons = alloc::vec::Vec::new();

    for &(id, receipt) in entries {
        let reasons = receipt_staleness_reasons(receipt, expected_repo_revs, expected_host_gens, now_unix_secs);
        if !reasons.is_empty() {
            stale_entries.push((id, receipt));
            stale_reasons.extend(reasons);
            continue;
        }
        match receipt.status {
            RisingTideStatus::Verified => fresh_verified.push((id, receipt)),
            RisingTideStatus::NotApplicable => fresh_na.push((id, receipt)),
            RisingTideStatus::Failed => {
                stale_entries.push((id, receipt));
                stale_reasons.push(alloc::format!("host `{}` recorded status=failed", receipt.host));
            }
        }
    }

    if !fresh_verified.is_empty() && stale_entries.is_empty() {
        return summarize_entries(MatrixCellState::Verified, &fresh_verified, alloc::vec::Vec::new());
    }
    if !fresh_verified.is_empty() {
        // Fresh verified receipt exists on at least one host, while another host is stale/failed.
        // Fail closed on mixed freshness by surfacing stale reasons and marking Stale.
        let mut combined = fresh_verified;
        combined.extend(stale_entries);
        return summarize_entries(MatrixCellState::Stale, &combined, stale_reasons);
    }
    if !fresh_na.is_empty() && stale_entries.is_empty() {
        return summarize_entries(MatrixCellState::NotApplicable, &fresh_na, alloc::vec::Vec::new());
    }
    let mut combined = stale_entries;
    combined.extend(fresh_na);
    summarize_entries(MatrixCellState::Stale, &combined, stale_reasons)
}

fn build_world_promotion_cell(cells: &alloc::collections::BTreeMap<MatrixColumn, MatrixCell>) -> MatrixCell {
    let live_columns = [
        MatrixColumn::DeterministicChaosControlVm,
        MatrixColumn::FreshPhysicalHost,
        MatrixColumn::CrossHostLive,
    ];
    let all_provenance = [
        MatrixColumn::LoopbackUnit,
        MatrixColumn::CassetteReplay,
        MatrixColumn::DeterministicChaosControlVm,
        MatrixColumn::FreshPhysicalHost,
        MatrixColumn::CrossHostLive,
    ];

    let mut refs = alloc::collections::BTreeSet::new();
    let mut hosts = alloc::collections::BTreeSet::new();
    let mut non_claims = alloc::collections::BTreeSet::new();
    let mut stale_reasons = alloc::collections::BTreeSet::new();

    let mut has_any_recorded = false;
    let mut has_any_stale = false;
    let mut has_live_verified = false;
    let mut has_live_not_applicable = false;
    let mut has_unit_or_cassette_verified = false;

    for col in all_provenance {
        let Some(cell) = cells.get(&col) else {
            continue;
        };
        if cell.state != MatrixCellState::NotRecorded {
            has_any_recorded = true;
        }
        if cell.state == MatrixCellState::Stale {
            has_any_stale = true;
            for reason in &cell.stale_reasons {
                stale_reasons.insert(reason.clone());
            }
        }
        if live_columns.contains(&col) {
            if cell.state == MatrixCellState::Verified {
                has_live_verified = true;
            } else if cell.state == MatrixCellState::NotApplicable {
                has_live_not_applicable = true;
            }
            for receipt_ref in &cell.receipt_blake3_refs {
                refs.insert(receipt_ref.clone());
            }
            for host_name in &cell.hosts {
                hosts.insert(host_name.clone());
            }
            for non_claim in &cell.non_claims {
                non_claims.insert(non_claim.clone());
            }
        } else if cell.state == MatrixCellState::Verified {
            has_unit_or_cassette_verified = true;
        }
    }

    let state = if !has_any_recorded {
        MatrixCellState::NotRecorded
    } else if has_any_stale {
        MatrixCellState::Stale
    } else if has_live_verified {
        MatrixCellState::Verified
    } else if has_live_not_applicable && !has_unit_or_cassette_verified {
        MatrixCellState::NotApplicable
    } else {
        if has_unit_or_cassette_verified {
            non_claims.insert(alloc::string::String::from(
                "unit/cassette provenance cannot substitute for VM/physical/cross-host promotion",
            ));
        }
        MatrixCellState::NotRecorded
    };

    MatrixCell {
        state,
        receipt_blake3_refs: refs.into_iter().collect(),
        hosts: hosts.into_iter().collect(),
        non_claims: non_claims.into_iter().collect(),
        stale_reasons: stale_reasons.into_iter().collect(),
    }
}

fn summarize_entries(
    state: MatrixCellState,
    entries: &[(&str, &RisingTideReceipt)],
    stale_reasons: alloc::vec::Vec<alloc::string::String>,
) -> MatrixCell {
    let mut refs = alloc::collections::BTreeSet::new();
    let mut hosts = alloc::collections::BTreeSet::new();
    let mut non_claims = alloc::collections::BTreeSet::new();
    let mut dedup_stale = alloc::collections::BTreeSet::new();

    for &(id, receipt) in entries {
        refs.insert(alloc::string::String::from(id));
        hosts.insert(receipt.host.clone());
        for nc in &receipt.non_claims {
            non_claims.insert(nc.clone());
        }
    }
    for reason in stale_reasons {
        dedup_stale.insert(reason);
    }

    MatrixCell {
        state,
        receipt_blake3_refs: refs.into_iter().collect(),
        hosts: hosts.into_iter().collect(),
        non_claims: non_claims.into_iter().collect(),
        stale_reasons: dedup_stale.into_iter().collect(),
    }
}

fn receipt_staleness_reasons(
    receipt: &RisingTideReceipt,
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    expected_host_gens: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    now_unix_secs: u64,
) -> alloc::vec::Vec<alloc::string::String> {
    let mut reasons = alloc::vec::Vec::new();
    if let Some(expected_rev) = expected_repo_revs.get(&receipt.repo)
        && expected_rev != &receipt.git_rev
    {
        reasons.push(alloc::format!(
            "repo `{}` git_rev `{}` != expected `{expected_rev}`",
            receipt.repo,
            receipt.git_rev
        ));
    }
    if let Some(expected_gen) = expected_host_gens.get(&receipt.host)
        && expected_gen != &receipt.generation_blake3
    {
        reasons.push(alloc::format!(
            "host `{}` generation `{}` != expected `{expected_gen}`",
            receipt.host,
            receipt.generation_blake3
        ));
    }
    if receipt.is_ttl_expired(now_unix_secs) {
        reasons.push(alloc::format!(
            "host `{}` receipt TTL expired at {} (now={now_unix_secs})",
            receipt.host,
            receipt.recorded_at_unix_secs.saturating_add(receipt.ttl_secs)
        ));
    }
    reasons
}

/// Renders an Ed25519 verifying key as a canonical 64-char lowercase hex key identifier.
pub fn verifying_key_id(key: &ed25519_dalek::VerifyingKey) -> alloc::string::String {
    encode_hex(&key.to_bytes())
}

/// Parses an Ed25519 verifying key from either `<64-hex>` or `ed25519:<64-hex>`.
pub fn parse_verifying_key_id(raw: &str) -> Result<ed25519_dalek::VerifyingKey, RisingTideError> {
    let hex_part = raw.strip_prefix("ed25519:").unwrap_or(raw);
    if hex_part.len() != ED25519_PUBKEY_HEX_LEN {
        return Err(RisingTideError::InvalidSignerKeyId(alloc::format!(
            "expected {ED25519_PUBKEY_HEX_LEN} lowercase hex chars, got {}",
            hex_part.len()
        )));
    }
    let mut bytes = [0u8; 32];
    decode_lowercase_hex_into(hex_part, &mut bytes)
        .map_err(|detail| RisingTideError::InvalidSignerKeyId(alloc::string::String::from(detail)))?;
    ed25519_dalek::VerifyingKey::from_bytes(&bytes)
        .map_err(|error| RisingTideError::InvalidSignerKeyId(alloc::format!("{error}")))
}

fn verify_receipt_integrity_and_trust(
    receipt: &RisingTideReceipt,
    trusted_pubkeys: &[ed25519_dalek::VerifyingKey],
) -> Result<ed25519_dalek::VerifyingKey, RisingTideError> {
    if trusted_pubkeys.is_empty() {
        return Err(RisingTideError::EmptyTrustedKeyset);
    }
    let key = receipt.verify_signature()?;
    if !is_key_trusted(&key, trusted_pubkeys) {
        return Err(RisingTideError::UntrustedSigner(receipt.signer_key_id.clone()));
    }
    Ok(key)
}

fn map_integrity_error(error: &RisingTideError) -> ReceiptRejectionReason {
    match error {
        RisingTideError::EmptyNonClaims | RisingTideError::BlankNonClaim { .. } => {
            ReceiptRejectionReason::EmptyNonClaims
        }
        RisingTideError::InvalidSignature(_) | RisingTideError::InvalidSignerKeyId(_) => {
            ReceiptRejectionReason::InvalidSignature
        }
        RisingTideError::EmptyTrustedKeyset | RisingTideError::UntrustedSigner(_) => {
            ReceiptRejectionReason::UntrustedSigner
        }
        _ => ReceiptRejectionReason::InvalidFields,
    }
}

fn is_key_trusted(key: &ed25519_dalek::VerifyingKey, trusted: &[ed25519_dalek::VerifyingKey]) -> bool {
    let target = key.to_bytes();
    trusted.iter().any(|candidate| candidate.to_bytes() == target)
}

fn verify_ed25519_strict(
    key: &ed25519_dalek::VerifyingKey,
    payload: &[u8],
    signature_hex: &str,
) -> Result<(), RisingTideError> {
    if signature_hex.len() != ED25519_SIG_HEX_LEN {
        return Err(RisingTideError::InvalidSignature(alloc::format!(
            "expected {ED25519_SIG_HEX_LEN} lowercase hex chars, got {}",
            signature_hex.len()
        )));
    }
    let mut sig_bytes = [0u8; 64];
    decode_lowercase_hex_into(signature_hex, &mut sig_bytes)
        .map_err(|detail| RisingTideError::InvalidSignature(alloc::string::String::from(detail)))?;
    let signature = ed25519_dalek::Signature::from_bytes(&sig_bytes);
    key.verify_strict(payload, &signature)
        .map_err(|error| RisingTideError::InvalidSignature(alloc::format!("{error}")))
}

fn dedup_classes(classes: &[RisingTideProvenanceClass]) -> alloc::vec::Vec<RisingTideProvenanceClass> {
    let mut unique = alloc::collections::BTreeSet::new();
    for &class in classes {
        unique.insert(class);
    }
    unique.into_iter().collect()
}

fn require_non_empty(value: &str, field: &'static str) -> Result<(), RisingTideError> {
    if value.trim().is_empty() {
        Err(RisingTideError::EmptyField(field))
    } else {
        Ok(())
    }
}

fn validate_non_claims(non_claims: &[alloc::string::String]) -> Result<(), RisingTideError> {
    if non_claims.is_empty() {
        return Err(RisingTideError::EmptyNonClaims);
    }
    for (index, item) in non_claims.iter().enumerate() {
        if item.trim().is_empty() {
            return Err(RisingTideError::BlankNonClaim { index });
        }
    }
    Ok(())
}

pub fn validate_blake3_hex(value: &str, field: &'static str) -> Result<(), RisingTideError> {
    if value.len() != BLAKE3_HEX_LEN {
        return Err(RisingTideError::InvalidHexDigest {
            field,
            detail: "must be exactly 64 lowercase hex characters",
        });
    }
    if !value.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)) {
        return Err(RisingTideError::InvalidHexDigest {
            field,
            detail: "must contain only lowercase hex digits 0-9a-f",
        });
    }
    Ok(())
}

fn push_len_prefixed_str(buf: &mut alloc::vec::Vec<u8>, value: &str) {
    buf.extend_from_slice(&(value.len() as u64).to_le_bytes());
    buf.extend_from_slice(value.as_bytes());
}

fn push_opt_str(buf: &mut alloc::vec::Vec<u8>, value: Option<&str>) {
    match value {
        None => buf.push(0u8),
        Some(text) => {
            buf.push(1u8);
            push_len_prefixed_str(buf, text);
        }
    }
}

fn push_str_slice(buf: &mut alloc::vec::Vec<u8>, values: &[alloc::string::String]) {
    buf.extend_from_slice(&(values.len() as u64).to_le_bytes());
    for item in values {
        push_len_prefixed_str(buf, item);
    }
}

fn encode_hex(bytes: &[u8]) -> alloc::string::String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = alloc::string::String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(DIGITS[usize::from(byte >> 4)] as char);
        out.push(DIGITS[usize::from(byte & 0x0f)] as char);
    }
    out
}

fn decode_lowercase_hex_into(hex: &str, out: &mut [u8]) -> Result<(), &'static str> {
    let bytes = hex.as_bytes();
    if bytes.len() != out.len() * 2 {
        return Err("unexpected hex length");
    }
    for (index, slot) in out.iter_mut().enumerate() {
        let high = decode_lowercase_nibble(bytes[index * 2])?;
        let low = decode_lowercase_nibble(bytes[index * 2 + 1])?;
        *slot = (high << 4) | low;
    }
    Ok(())
}

fn decode_lowercase_nibble(byte: u8) -> Result<u8, &'static str> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        _ => Err("must contain only lowercase hex digits 0-9a-f"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_signing_key(seed_byte: u8) -> ed25519_dalek::SigningKey {
        ed25519_dalek::SigningKey::from_bytes(&[seed_byte; 32])
    }

    fn test_gen_hex(label: &str) -> alloc::string::String {
        alloc::string::String::from(blake3::hash(label.as_bytes()).to_hex().as_str())
    }

    fn make_signed_receipt(
        key: &ed25519_dalek::SigningKey,
        repo: &str,
        git_rev: &str,
        host: &str,
        generation: &str,
        provenance_class: RisingTideProvenanceClass,
        status: RisingTideStatus,
        recorded_at_unix_secs: u64,
        ttl_secs: u64,
    ) -> RisingTideReceipt {
        let mut receipt = RisingTideReceipt {
            schema: alloc::string::String::from(RISING_TIDE_RECEIPT_SCHEMA),
            repo: alloc::string::String::from(repo),
            git_rev: alloc::string::String::from(git_rev),
            host: alloc::string::String::from(host),
            arch: alloc::string::String::from("x86_64-linux"),
            generation_blake3: alloc::string::String::from(generation),
            provenance_class,
            status,
            profile: Some(alloc::string::String::from("aspen-rising-tide-v1")),
            replay_digest_blake3: Some(test_gen_hex("replay-digest")),
            guest_image_closure_digest: Some(test_gen_hex("guest-closure")),
            non_claims: alloc::vec![alloc::string::String::from("does not claim WAN multi-region failover")],
            recorded_at_unix_secs,
            fabric_logical_tick: 42,
            ttl_secs,
            signer_key_id: alloc::string::String::new(),
            signature_hex: alloc::string::String::new(),
        };
        receipt.sign_with_key(key).expect("sign valid receipt");
        receipt
    }

    #[test]
    fn anti_substitution_matrix_enforces_strict_slot_isolation() {
        for candidate in RisingTideProvenanceClass::ALL {
            for required in RisingTideProvenanceClass::ALL {
                assert_eq!(
                    candidate.can_satisfy(required),
                    candidate == required,
                    "candidate={candidate:?} required={required:?}"
                );
            }
        }
        assert!(
            !RisingTideProvenanceClass::LoopbackUnit
                .can_satisfy(RisingTideProvenanceClass::DeterministicChaosControlVm)
        );
        assert!(!RisingTideProvenanceClass::LoopbackUnit.can_satisfy(RisingTideProvenanceClass::FreshPhysicalHost));
        assert!(!RisingTideProvenanceClass::LoopbackUnit.can_satisfy(RisingTideProvenanceClass::CrossHostLive));
        assert!(
            !RisingTideProvenanceClass::CassetteReplay
                .can_satisfy(RisingTideProvenanceClass::DeterministicChaosControlVm)
        );
        assert!(!RisingTideProvenanceClass::CassetteReplay.can_satisfy(RisingTideProvenanceClass::FreshPhysicalHost));
        assert!(!RisingTideProvenanceClass::CassetteReplay.can_satisfy(RisingTideProvenanceClass::CrossHostLive));
        assert!(
            !RisingTideProvenanceClass::FreshPhysicalHost
                .can_satisfy(RisingTideProvenanceClass::DeterministicChaosControlVm)
        );
        assert!(!RisingTideProvenanceClass::FreshPhysicalHost.can_satisfy(RisingTideProvenanceClass::CrossHostLive));
    }

    #[test]
    fn receipt_sign_verify_and_tamper_detection() {
        let key = test_signing_key(7);
        let generation = test_gen_hex("gen-1");
        let receipt = make_signed_receipt(
            &key,
            "Aspen",
            "ba34236e6",
            "britton-desktop",
            &generation,
            RisingTideProvenanceClass::DeterministicChaosControlVm,
            RisingTideStatus::Verified,
            1_700_000_000,
            3600,
        );

        let verified_key = receipt.verify_signature().expect("valid signature verifies");
        assert_eq!(verified_key.to_bytes(), key.verifying_key().to_bytes());
        receipt.verify_signature_with_key(&key.verifying_key()).expect("explicit verifying key matches");

        let other_key = test_signing_key(9);
        assert!(matches!(
            receipt.verify_signature_with_key(&other_key.verifying_key()),
            Err(RisingTideError::UntrustedSigner(_))
        ));

        let original_id = receipt.receipt_blake3();
        assert_eq!(original_id.len(), 64);
        assert!(receipt.canonical_signing_payload().starts_with(RISING_TIDE_RECEIPT_SIGNING_DOMAIN));

        // Length-prefixed canonical encoding prevents field-boundary ambiguity.
        let mut split_a = receipt.clone();
        split_a.repo = alloc::string::String::from("ab");
        split_a.git_rev = alloc::string::String::from("c");
        let mut split_b = receipt.clone();
        split_b.repo = alloc::string::String::from("a");
        split_b.git_rev = alloc::string::String::from("bc");
        assert_ne!(split_a.canonical_signing_payload(), split_b.canonical_signing_payload());

        // Tamper with git_rev -> signature verification fails and receipt ID changes.
        let mut tampered_rev = receipt.clone();
        tampered_rev.git_rev = alloc::string::String::from("deadbeef0");
        assert!(matches!(tampered_rev.verify_signature(), Err(RisingTideError::InvalidSignature(_))));
        assert_ne!(tampered_rev.receipt_blake3(), original_id);

        // Tamper with status -> signature verification fails.
        let mut tampered_status = receipt.clone();
        tampered_status.status = RisingTideStatus::Failed;
        assert!(matches!(tampered_status.verify_signature(), Err(RisingTideError::InvalidSignature(_))));

        // Tamper with non_claims -> signature verification fails.
        let mut tampered_nc = receipt.clone();
        tampered_nc.non_claims.push(alloc::string::String::from("extra"));
        assert!(matches!(tampered_nc.verify_signature(), Err(RisingTideError::InvalidSignature(_))));

        // Uppercase hex digest rejected.
        let mut bad_hex = receipt.clone();
        bad_hex.generation_blake3 = generation.to_ascii_uppercase();
        assert!(matches!(bad_hex.validate_fields(), Err(RisingTideError::InvalidHexDigest { .. })));

        // Empty non_claims fails even before signing.
        let mut empty_nc = receipt;
        empty_nc.non_claims.clear();
        assert!(matches!(empty_nc.sign_with_key(&key), Err(RisingTideError::EmptyNonClaims)));
    }

    #[test]
    fn promotion_gate_enforces_staleness_substitution_not_applicable_and_signatures() {
        let key = test_signing_key(11);
        let generation = test_gen_hex("candidate-gen");
        let wrong_gen = test_gen_hex("old-gen");
        let mut expected_revs = alloc::collections::BTreeMap::new();
        expected_revs.insert(alloc::string::String::from("Aspen"), alloc::string::String::from("ba34236e6"));

        let required = [
            RisingTideProvenanceClass::DeterministicChaosControlVm,
            RisingTideProvenanceClass::FreshPhysicalHost,
        ];

        // 1. Happy path: both required classes verified & fresh.
        let vm = make_signed_receipt(
            &key,
            "Aspen",
            "ba34236e6",
            "britton-desktop",
            &generation,
            RisingTideProvenanceClass::DeterministicChaosControlVm,
            RisingTideStatus::Verified,
            1000,
            600,
        );
        let phys = make_signed_receipt(
            &key,
            "Aspen",
            "ba34236e6",
            "aspen1",
            &generation,
            RisingTideProvenanceClass::FreshPhysicalHost,
            RisingTideStatus::Verified,
            1000,
            600,
        );
        let trusted = [key.verifying_key()];
        let allow = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[vm.clone(), phys.clone()],
            1600,
            None,
            &trusted,
        );
        assert!(allow.allowed);
        assert_eq!(allow.decision, PromotionDecision::Allow);
        assert!(allow.missing_classes.is_empty());

        // 2. TTL expired by 1 second -> denied.
        let expired = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[vm.clone(), phys.clone()],
            1601,
            None,
            &trusted,
        );
        assert!(!expired.allowed);
        assert_eq!(expired.decision, PromotionDecision::Deny);
        assert_eq!(expired.missing_classes.len(), 2);
        assert!(expired.rejected_receipts.iter().all(|r| r.reason == ReceiptRejectionReason::TtlExpired));

        // 3. Generation mismatch -> denied.
        let stale_gen = make_signed_receipt(
            &key,
            "Aspen",
            "ba34236e6",
            "aspen1",
            &wrong_gen,
            RisingTideProvenanceClass::FreshPhysicalHost,
            RisingTideStatus::Verified,
            1000,
            600,
        );
        let gen_deny = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[vm.clone(), stale_gen],
            1200,
            None,
            &trusted,
        );
        assert!(!gen_deny.allowed);
        assert_eq!(gen_deny.missing_classes, alloc::vec![RisingTideProvenanceClass::FreshPhysicalHost]);
        assert!(gen_deny.rejected_receipts.iter().any(|r| r.reason == ReceiptRejectionReason::GenerationMismatch));

        // 4. git_rev mismatch -> denied.
        let stale_rev = make_signed_receipt(
            &key,
            "Aspen",
            "000000000",
            "aspen1",
            &generation,
            RisingTideProvenanceClass::FreshPhysicalHost,
            RisingTideStatus::Verified,
            1000,
            600,
        );
        let rev_deny = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[vm.clone(), stale_rev],
            1200,
            None,
            &trusted,
        );
        assert!(!rev_deny.allowed);
        assert!(rev_deny.rejected_receipts.iter().any(|r| r.reason == ReceiptRejectionReason::GitRevMismatch));

        // 5. Substitution attempt: LoopbackUnit and CassetteReplay CANNOT satisfy FreshPhysicalHost.
        let unit = make_signed_receipt(
            &key,
            "Aspen",
            "ba34236e6",
            "aspen1",
            &generation,
            RisingTideProvenanceClass::LoopbackUnit,
            RisingTideStatus::Verified,
            1000,
            600,
        );
        let cassette = make_signed_receipt(
            &key,
            "Aspen",
            "ba34236e6",
            "aspen1",
            &generation,
            RisingTideProvenanceClass::CassetteReplay,
            RisingTideStatus::Verified,
            1000,
            600,
        );
        let sub_deny = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[vm.clone(), unit, cassette],
            1200,
            None,
            &trusted,
        );
        assert!(!sub_deny.allowed);
        assert_eq!(sub_deny.missing_classes, alloc::vec![RisingTideProvenanceClass::FreshPhysicalHost]);
        assert!(
            sub_deny
                .rejected_receipts
                .iter()
                .any(|r| r.reason == ReceiptRejectionReason::ProvenanceSubstitution)
        );

        // 6. NotApplicable and Failed NEVER pass promotion.
        let na_phys = make_signed_receipt(
            &key,
            "Aspen",
            "ba34236e6",
            "britton-mac-pro",
            &generation,
            RisingTideProvenanceClass::FreshPhysicalHost,
            RisingTideStatus::NotApplicable,
            1000,
            600,
        );
        let na_deny = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[vm.clone(), na_phys],
            1200,
            None,
            &trusted,
        );
        assert!(!na_deny.allowed);
        assert!(na_deny.rejected_receipts.iter().any(|r| r.reason == ReceiptRejectionReason::StatusNotVerified));

        let failed_phys = make_signed_receipt(
            &key,
            "Aspen",
            "ba34236e6",
            "aspen1",
            &generation,
            RisingTideProvenanceClass::FreshPhysicalHost,
            RisingTideStatus::Failed,
            1000,
            600,
        );
        let failed_deny = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[vm.clone(), failed_phys],
            1200,
            None,
            &trusted,
        );
        assert!(!failed_deny.allowed);

        // 7. Tampered signature -> denied.
        let mut forged = phys.clone();
        forged.host = alloc::string::String::from("evil-host");
        let sig_deny = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[vm.clone(), forged],
            1200,
            None,
            &trusted,
        );
        assert!(!sig_deny.allowed);
        assert!(sig_deny.rejected_receipts.iter().any(|r| r.reason == ReceiptRejectionReason::InvalidSignature));

        // 8. Trusted pubkey pinning rejects receipts from untrusted signers and empty keysets.
        let other_key = test_signing_key(99);
        let untrusted_deny = evaluate_world_promotion_with_trusted_keys(
            &generation,
            &expected_revs,
            &required,
            &[vm.clone(), phys.clone()],
            1200,
            None,
            &[other_key.verifying_key()],
        );
        assert!(!untrusted_deny.allowed);
        assert!(untrusted_deny.rejected_receipts.iter().all(|r| r.reason == ReceiptRejectionReason::UntrustedSigner));

        let empty_keys_deny = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[vm.clone(), phys.clone()],
            1200,
            None,
            &[],
        );
        assert!(!empty_keys_deny.allowed);
        assert!(empty_keys_deny.reasons.iter().any(|reason| reason.contains("trusted_pubkeys must be non-empty")));

        // 9. Empty required_classes or malformed candidate_gen fails closed.
        assert!(
            !evaluate_world_promotion(
                &generation,
                &expected_revs,
                &[],
                &[vm.clone(), phys.clone()],
                1200,
                None,
                &trusted
            )
            .allowed
        );
        assert!(
            !evaluate_world_promotion("not-hex", &expected_revs, &required, &[vm, phys], 1200, None, &trusted).allowed
        );
    }

    #[test]
    fn hardware_break_glass_requires_valid_signature_non_claims_and_approver_kind() {
        let bg_key = test_signing_key(21);
        let trusted = [bg_key.verifying_key()];
        let generation = test_gen_hex("emergency-gen");
        let expected_revs = alloc::collections::BTreeMap::new();
        let required = [RisingTideProvenanceClass::CrossHostLive];

        // Valid break-glass with iphone-secure-enclave-faceid passes.
        let mut valid_bg = HardwareBreakGlass {
            schema: alloc::string::String::from(RISING_TIDE_BREAK_GLASS_SCHEMA),
            candidate_generation_blake3: generation.clone(),
            approver_kind: alloc::string::String::from("iphone-secure-enclave-faceid"),
            reason: alloc::string::String::from("emergency security patch during peer maintenance"),
            non_claims: alloc::vec![alloc::string::String::from("cross-host live quorum not yet re-run")],
            issued_at_unix_secs: 1000,
            expires_at_unix_secs: 2000,
            signer_key_id: alloc::string::String::new(),
            signature_hex: alloc::string::String::new(),
        };
        valid_bg.sign_with_key(&bg_key).expect("sign break-glass");

        // Self-signed break-glass with empty or mismatched trusted_pubkeys MUST fail closed!
        assert!(matches!(valid_bg.verify(&generation, 1500, &[]), Err(RisingTideError::EmptyTrustedKeyset)));
        let attacker_key = test_signing_key(77);
        let mut self_signed_bg = valid_bg.clone();
        self_signed_bg.sign_with_key(&attacker_key).expect("sign attacker break-glass");
        assert!(matches!(
            self_signed_bg.verify(&generation, 1500, &trusted),
            Err(RisingTideError::UntrustedSigner(_))
        ));
        let deny_empty_bg =
            evaluate_world_promotion(&generation, &expected_revs, &required, &[], 1500, Some(valid_bg.clone()), &[]);
        assert!(!deny_empty_bg.allowed);
        let deny_untrusted_bg =
            evaluate_world_promotion(&generation, &expected_revs, &required, &[], 1500, Some(self_signed_bg), &trusted);
        assert!(!deny_untrusted_bg.allowed);

        let allowed = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[],
            1500,
            Some(valid_bg.clone()),
            &trusted,
        );
        assert!(allowed.allowed);
        assert_eq!(allowed.decision, PromotionDecision::AllowWithBreakGlass);
        assert!(allowed.break_glass_used);
        assert_eq!(allowed.break_glass_approver_kind.as_deref(), Some("iphone-secure-enclave-faceid"));

        // Valid break-glass with yubikey-piv also passes.
        let mut yubikey_bg = valid_bg.clone();
        yubikey_bg.approver_kind = alloc::string::String::from("yubikey-piv");
        yubikey_bg.sign_with_key(&bg_key).expect("sign yubikey break-glass");
        let allowed_yk =
            evaluate_world_promotion(&generation, &expected_revs, &required, &[], 1500, Some(yubikey_bg), &trusted);
        assert!(allowed_yk.allowed);
        assert_eq!(allowed_yk.break_glass_approver_kind.as_deref(), Some("yubikey-piv"));

        // Empty non_claims is rejected.
        let mut no_nc = valid_bg.clone();
        no_nc.non_claims.clear();
        let deny_no_nc =
            evaluate_world_promotion(&generation, &expected_revs, &required, &[], 1500, Some(no_nc), &trusted);
        assert!(!deny_no_nc.allowed);

        // Blank non_claims entry is rejected.
        let mut blank_nc = valid_bg.clone();
        blank_nc.non_claims = alloc::vec![alloc::string::String::from("   ")];
        let deny_blank_nc =
            evaluate_world_promotion(&generation, &expected_revs, &required, &[], 1500, Some(blank_nc), &trusted);
        assert!(!deny_blank_nc.allowed);

        // Unapproved software approver_kind is rejected.
        let mut soft_bg = valid_bg.clone();
        soft_bg.approver_kind = alloc::string::String::from("software-ci-bot");
        let deny_soft =
            evaluate_world_promotion(&generation, &expected_revs, &required, &[], 1500, Some(soft_bg), &trusted);
        assert!(!deny_soft.allowed);

        // Wrong candidate generation is rejected (anti-replay across generations).
        let other_gen = test_gen_hex("other-gen");
        let deny_replay = evaluate_world_promotion(
            &other_gen,
            &expected_revs,
            &required,
            &[],
            1500,
            Some(valid_bg.clone()),
            &trusted,
        );
        assert!(!deny_replay.allowed);

        // Expired break-glass is rejected.
        let deny_expired = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[],
            2001,
            Some(valid_bg.clone()),
            &trusted,
        );
        assert!(!deny_expired.allowed);

        // Tampered signature is rejected.
        let mut bad_sig = valid_bg;
        bad_sig.reason = alloc::string::String::from("tampered reason");
        let deny_sig =
            evaluate_world_promotion(&generation, &expected_revs, &required, &[], 1500, Some(bad_sig), &trusted);
        assert!(!deny_sig.allowed);
    }

    #[test]
    fn schedule_evaluation_honestly_skips_kvm_on_non_kvm_hosts_and_claims_with_fence() {
        let schedules = alloc::vec![
            RisingTideSchedule {
                schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
                schedule_id: alloc::string::String::from("chaos-vm-hourly"),
                profile: alloc::string::String::from("chaoscontrol-vm-tier1"),
                required_verify_kvm: true,
                required_arch: Some(alloc::string::String::from("x86_64-linux")),
                interval_secs: 3600,
                generation_fence: 1,
                next_due_unix_secs: 1000,
                last_claimed_by: None,
                last_receipt_blake3: None,
            },
            RisingTideSchedule {
                schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
                schedule_id: alloc::string::String::from("cross-host-live"),
                profile: alloc::string::String::from("aspen-mesh-live"),
                required_verify_kvm: false,
                required_arch: None,
                interval_secs: 1800,
                generation_fence: 1,
                next_due_unix_secs: 1000,
                last_claimed_by: None,
                last_receipt_blake3: None,
            },
            RisingTideSchedule {
                schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
                schedule_id: alloc::string::String::from("future-check"),
                profile: alloc::string::String::from("future"),
                required_verify_kvm: false,
                required_arch: None,
                interval_secs: 600,
                generation_fence: 1,
                next_due_unix_secs: 2000,
                last_claimed_by: None,
                last_receipt_blake3: None,
            },
        ];

        // Non-KVM macOS/aarch64 host honestly skips KVM schedule and only claims non-KVM due work.
        let mac_host = HostCapabilityProfile {
            host: alloc::string::String::from("britton-mac-pro"),
            arch: alloc::string::String::from("aarch64-darwin"),
            verify_kvm: false,
            dev_kvm_present: false,
            lan_ip: Some(alloc::string::String::from("192.168.1.50")),
            generation_blake3: None,
        };
        let mac_eval = evaluate_due_schedules(&schedules, &mac_host, 1200);
        assert_eq!(mac_eval.due.len(), 1);
        assert_eq!(mac_eval.due[0].schedule_id, "cross-host-live");
        assert_eq!(mac_eval.skipped.len(), 2);
        assert_eq!(mac_eval.skipped[0].schedule_id, "chaos-vm-hourly");
        assert_eq!(mac_eval.skipped[0].reason, ScheduleSkipReason::VerifyKvmDisabled);
        assert_eq!(mac_eval.skipped[1].schedule_id, "future-check");
        assert_eq!(mac_eval.skipped[1].reason, ScheduleSkipReason::NotYetDue);

        // KVM-enabled x86_64 host without /dev/kvm skips KVM honestly with DevKvmAbsent.
        let no_dev_kvm = HostCapabilityProfile {
            host: alloc::string::String::from("aspen-no-dev"),
            arch: alloc::string::String::from("x86_64-linux"),
            verify_kvm: true,
            dev_kvm_present: false,
            lan_ip: None,
            generation_blake3: None,
        };
        let no_dev_eval = evaluate_due_schedules(&schedules, &no_dev_kvm, 1200);
        assert!(
            no_dev_eval
                .skipped
                .iter()
                .any(|s| s.schedule_id == "chaos-vm-hourly" && s.reason == ScheduleSkipReason::DevKvmAbsent)
        );

        // Full KVM x86_64 host gets both due schedules and bumps generation_fence on claim.
        let kvm_host = HostCapabilityProfile {
            host: alloc::string::String::from("britton-desktop"),
            arch: alloc::string::String::from("x86_64-linux"),
            verify_kvm: true,
            dev_kvm_present: true,
            lan_ip: Some(alloc::string::String::from("192.168.1.10")),
            generation_blake3: Some(test_gen_hex("desktop-gen")),
        };
        let kvm_eval = evaluate_due_schedules(&schedules, &kvm_host, 1200);
        assert_eq!(kvm_eval.due.len(), 2);
        let claimed = claim_schedule_window(&kvm_eval.due[0], &kvm_host, 1200).expect("claim due schedule");
        assert_eq!(claimed.generation_fence, 2);
        assert_eq!(claimed.next_due_unix_secs, 1200 + 3600);
        assert_eq!(claimed.last_claimed_by.as_deref(), Some("britton-desktop"));

        // Re-claiming the same window immediately fails because next_due_unix_secs advanced.
        assert!(matches!(
            claim_schedule_window(&claimed, &kvm_host, 1200),
            Err(RisingTideError::ScheduleNotDue { .. })
        ));
    }

    #[test]
    fn fleet_capability_matrix_projects_9_repos_by_6_columns_deterministically() {
        let key = test_signing_key(33);
        let gen_desktop = test_gen_hex("desktop-gen-v1");
        let gen_mac = test_gen_hex("mac-gen-v1");
        let gen_old = test_gen_hex("old-gen-v0");

        let mut expected_revs = alloc::collections::BTreeMap::new();
        expected_revs.insert(alloc::string::String::from("Aspen"), alloc::string::String::from("ba34236e6"));
        expected_revs.insert(alloc::string::String::from("Kiln"), alloc::string::String::from("111111111"));

        let mut expected_gens = alloc::collections::BTreeMap::new();
        expected_gens.insert(alloc::string::String::from("britton-desktop"), gen_desktop.clone());
        expected_gens.insert(alloc::string::String::from("britton-mac-pro"), gen_mac.clone());

        let aspen_vm = make_signed_receipt(
            &key,
            "Aspen",
            "ba34236e6",
            "britton-desktop",
            &gen_desktop,
            RisingTideProvenanceClass::DeterministicChaosControlVm,
            RisingTideStatus::Verified,
            1000,
            600,
        );
        let kiln_stale = make_signed_receipt(
            &key,
            "Kiln",
            "000000000",
            "britton-desktop",
            &gen_old,
            RisingTideProvenanceClass::FreshPhysicalHost,
            RisingTideStatus::Verified,
            1000,
            600,
        );
        let darwin_na = make_signed_receipt(
            &key,
            "Onix-Darwin",
            "darwin-rev",
            "britton-mac-pro",
            &gen_mac,
            RisingTideProvenanceClass::DeterministicChaosControlVm,
            RisingTideStatus::NotApplicable,
            1000,
            600,
        );
        let mantle_unit_only = make_signed_receipt(
            &key,
            "Mantle",
            "mantle-rev",
            "britton-desktop",
            &gen_desktop,
            RisingTideProvenanceClass::LoopbackUnit,
            RisingTideStatus::Verified,
            1000,
            600,
        );

        let trusted = [key.verifying_key()];
        let matrix = project_fleet_capability_matrix(
            &[aspen_vm.clone(), kiln_stale.clone(), darwin_na, mantle_unit_only],
            &expected_revs,
            &expected_gens,
            1200,
            &trusted,
        );

        // Empty trusted_pubkeys MUST fail closed and reject every self-signed receipt.
        let empty_matrix =
            project_fleet_capability_matrix(&[aspen_vm.clone(), kiln_stale], &expected_revs, &expected_gens, 1200, &[]);
        assert_eq!(empty_matrix.rejected_receipts.len(), 2);
        assert!(
            empty_matrix
                .rejected_receipts
                .iter()
                .all(|rejected| rejected.reason == ReceiptRejectionReason::UntrustedSigner)
        );
        let empty_aspen = empty_matrix.rows.iter().find(|r| r.repo == "Aspen").expect("Aspen row");
        assert_eq!(empty_aspen.cells[&MatrixColumn::DeterministicChaosControlVm].state, MatrixCellState::NotRecorded);

        assert_eq!(matrix.rows.len(), 9);
        assert_eq!(matrix.columns.len(), 6);
        let repo_names: alloc::vec::Vec<&str> = matrix.rows.iter().map(|r| r.repo.as_str()).collect();
        assert_eq!(repo_names, RISING_TIDE_REPOS);
        for row in &matrix.rows {
            assert_eq!(row.cells.len(), 6);
        }

        let aspen = matrix.rows.iter().find(|r| r.repo == "Aspen").expect("Aspen row");
        assert_eq!(aspen.cells[&MatrixColumn::DeterministicChaosControlVm].state, MatrixCellState::Verified);
        assert_eq!(aspen.cells[&MatrixColumn::DeterministicChaosControlVm].receipt_blake3_refs, alloc::vec![
            aspen_vm.receipt_blake3()
        ]);
        assert!(!aspen.cells[&MatrixColumn::DeterministicChaosControlVm].non_claims.is_empty());
        assert_eq!(aspen.cells[&MatrixColumn::WorldPromotion].state, MatrixCellState::Verified);

        let kiln = matrix.rows.iter().find(|r| r.repo == "Kiln").expect("Kiln row");
        assert_eq!(kiln.cells[&MatrixColumn::FreshPhysicalHost].state, MatrixCellState::Stale);
        assert_eq!(kiln.cells[&MatrixColumn::WorldPromotion].state, MatrixCellState::Stale);

        let darwin = matrix.rows.iter().find(|r| r.repo == "Onix-Darwin").expect("Onix-Darwin row");
        assert_eq!(darwin.cells[&MatrixColumn::DeterministicChaosControlVm].state, MatrixCellState::NotApplicable);
        assert_eq!(darwin.cells[&MatrixColumn::WorldPromotion].state, MatrixCellState::NotApplicable);

        // Unit tests alone cannot mark WorldPromotion as Verified.
        let mantle = matrix.rows.iter().find(|r| r.repo == "Mantle").expect("Mantle row");
        assert_eq!(mantle.cells[&MatrixColumn::LoopbackUnit].state, MatrixCellState::Verified);
        assert_eq!(mantle.cells[&MatrixColumn::WorldPromotion].state, MatrixCellState::NotRecorded);

        let onixos = matrix.rows.iter().find(|r| r.repo == "OnixOS").expect("OnixOS row");
        assert_eq!(onixos.cells[&MatrixColumn::LoopbackUnit].state, MatrixCellState::NotRecorded);
    }

    #[test]
    fn matrix_rejects_tampered_untrusted_and_handles_superseding_and_ttl() {
        let trusted_key = test_signing_key(41);
        let untrusted_key = test_signing_key(42);
        let gen_a = test_gen_hex("gen-a");

        let expected_revs = alloc::collections::BTreeMap::new();
        let expected_gens = alloc::collections::BTreeMap::new();

        // Tampered receipt must never verify a cell.
        let mut tampered = make_signed_receipt(
            &trusted_key,
            "Tile",
            "rev-1",
            "aspen1",
            &gen_a,
            RisingTideProvenanceClass::FreshPhysicalHost,
            RisingTideStatus::Verified,
            1000,
            600,
        );
        tampered.git_rev = alloc::string::String::from("rev-forged");

        // Untrusted receipt must be rejected when trusted_pubkeys is supplied.
        let untrusted = make_signed_receipt(
            &untrusted_key,
            "Noble",
            "rev-2",
            "aspen1",
            &gen_a,
            RisingTideProvenanceClass::CrossHostLive,
            RisingTideStatus::Verified,
            1000,
            600,
        );

        // Newer Verified supersedes older Failed on same host -> Verified.
        let old_fail = make_signed_receipt(
            &trusted_key,
            "ChaosControl",
            "rev-3",
            "britton-desktop",
            &gen_a,
            RisingTideProvenanceClass::DeterministicChaosControlVm,
            RisingTideStatus::Failed,
            900,
            600,
        );
        let new_pass = make_signed_receipt(
            &trusted_key,
            "ChaosControl",
            "rev-3",
            "britton-desktop",
            &gen_a,
            RisingTideProvenanceClass::DeterministicChaosControlVm,
            RisingTideStatus::Verified,
            1100,
            600,
        );

        // Expired TTL -> Stale.
        let expired = make_signed_receipt(
            &trusted_key,
            "Onix-Mesh",
            "rev-4",
            "aspen2",
            &gen_a,
            RisingTideProvenanceClass::CrossHostLive,
            RisingTideStatus::Verified,
            500,
            100,
        );

        let matrix = project_fleet_capability_matrix_with_trusted_keys(
            &[tampered, untrusted, old_fail, new_pass, expired],
            &expected_revs,
            &expected_gens,
            1200,
            &[trusted_key.verifying_key()],
        );

        assert_eq!(matrix.rejected_receipts.len(), 2);
        let tile = matrix.rows.iter().find(|r| r.repo == "Tile").expect("Tile row");
        assert_eq!(tile.cells[&MatrixColumn::FreshPhysicalHost].state, MatrixCellState::NotRecorded);

        let noble = matrix.rows.iter().find(|r| r.repo == "Noble").expect("Noble row");
        assert_eq!(noble.cells[&MatrixColumn::CrossHostLive].state, MatrixCellState::NotRecorded);

        let cc = matrix.rows.iter().find(|r| r.repo == "ChaosControl").expect("ChaosControl row");
        assert_eq!(cc.cells[&MatrixColumn::DeterministicChaosControlVm].state, MatrixCellState::Verified);

        let mesh = matrix.rows.iter().find(|r| r.repo == "Onix-Mesh").expect("Onix-Mesh row");
        assert_eq!(mesh.cells[&MatrixColumn::CrossHostLive].state, MatrixCellState::Stale);
    }

    #[test]
    fn schedule_evaluation_checks_arch_mismatch_and_invalid_interval() {
        let schedules = alloc::vec![
            RisingTideSchedule {
                schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
                schedule_id: alloc::string::String::from("arm-only"),
                profile: alloc::string::String::from("darwin-check"),
                required_verify_kvm: false,
                required_arch: Some(alloc::string::String::from("aarch64-darwin")),
                interval_secs: 300,
                generation_fence: 1,
                next_due_unix_secs: 100,
                last_claimed_by: None,
                last_receipt_blake3: None,
            },
            RisingTideSchedule {
                schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
                schedule_id: alloc::string::String::from("bad-zero-interval"),
                profile: alloc::string::String::from("broken"),
                required_verify_kvm: false,
                required_arch: None,
                interval_secs: 0,
                generation_fence: 1,
                next_due_unix_secs: 100,
                last_claimed_by: None,
                last_receipt_blake3: None,
            },
        ];

        let x86_host = HostCapabilityProfile {
            host: alloc::string::String::from("aspen1"),
            arch: alloc::string::String::from("x86_64-linux"),
            verify_kvm: true,
            dev_kvm_present: true,
            lan_ip: None,
            generation_blake3: None,
        };

        let eval = evaluate_due_schedules(&schedules, &x86_host, 500);
        assert!(eval.due.is_empty());
        assert_eq!(eval.skipped.len(), 2);
        assert_eq!(eval.skipped[0].schedule_id, "arm-only");
        assert_eq!(eval.skipped[0].reason, ScheduleSkipReason::ArchMismatch);
        assert_eq!(eval.skipped[1].schedule_id, "bad-zero-interval");
        assert_eq!(eval.skipped[1].reason, ScheduleSkipReason::InvalidSchedule);
    }

    #[test]
    fn promotion_gate_newer_failed_receipt_supersedes_older_verified_receipt() {
        let key = test_signing_key(61);
        let generation = test_gen_hex("supersede-gen");
        let mut expected_revs = alloc::collections::BTreeMap::new();
        expected_revs.insert(alloc::string::String::from("Aspen"), alloc::string::String::from("ba34236e6"));
        let required = [RisingTideProvenanceClass::FreshPhysicalHost];

        let older_verified = make_signed_receipt(
            &key,
            "Aspen",
            "ba34236e6",
            "aspen1",
            &generation,
            RisingTideProvenanceClass::FreshPhysicalHost,
            RisingTideStatus::Verified,
            1000,
            600,
        );
        let newer_failed = make_signed_receipt(
            &key,
            "Aspen",
            "ba34236e6",
            "aspen1",
            &generation,
            RisingTideProvenanceClass::FreshPhysicalHost,
            RisingTideStatus::Failed,
            1100,
            600,
        );

        let trusted = [key.verifying_key()];
        // Same host: newer Failed supersedes older Verified -> Deny (regardless of input slice order).
        let deny_fwd = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[older_verified.clone(), newer_failed.clone()],
            1200,
            None,
            &trusted,
        );
        assert!(!deny_fwd.allowed);
        assert_eq!(deny_fwd.decision, PromotionDecision::Deny);
        assert_eq!(deny_fwd.missing_classes, alloc::vec![RisingTideProvenanceClass::FreshPhysicalHost]);

        let deny_rev = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[newer_failed.clone(), older_verified.clone()],
            1200,
            None,
            &trusted,
        );
        assert!(!deny_rev.allowed);
        assert_eq!(deny_rev.decision, PromotionDecision::Deny);

        // Cross-host active failure also blocks promotion even if another host passed.
        let other_host_failed = make_signed_receipt(
            &key,
            "Aspen",
            "ba34236e6",
            "aspen2",
            &generation,
            RisingTideProvenanceClass::FreshPhysicalHost,
            RisingTideStatus::Failed,
            1100,
            600,
        );
        let deny_cross_host = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[older_verified.clone(), other_host_failed],
            1200,
            None,
            &trusted,
        );
        assert!(!deny_cross_host.allowed);
        assert_eq!(deny_cross_host.decision, PromotionDecision::Deny);

        // A still-newer Verified receipt on aspen1 supersedes the earlier Failed receipt -> Allow.
        let recovery_verified = make_signed_receipt(
            &key,
            "Aspen",
            "ba34236e6",
            "aspen1",
            &generation,
            RisingTideProvenanceClass::FreshPhysicalHost,
            RisingTideStatus::Verified,
            1150,
            600,
        );
        let allow_recovered = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[older_verified.clone(), newer_failed.clone(), recovery_verified],
            1200,
            None,
            &trusted,
        );
        assert!(allow_recovered.allowed);
        assert_eq!(allow_recovered.decision, PromotionDecision::Allow);

        // A forged (invalid signature) newer Failed receipt must NOT supersede a valid Verified receipt.
        let mut forged_failed = newer_failed;
        forged_failed.signature_hex = alloc::string::String::from("0").repeat(128);
        let allow_ignores_forged = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[older_verified, forged_failed],
            1200,
            None,
            &trusted,
        );
        assert!(allow_ignores_forged.allowed);
        assert!(
            allow_ignores_forged
                .rejected_receipts
                .iter()
                .any(|item| item.reason == ReceiptRejectionReason::InvalidSignature)
        );
    }

    #[test]
    fn hardware_break_glass_rejects_future_dated_token() {
        let bg_key = test_signing_key(62);
        let trusted = [bg_key.verifying_key()];
        let generation = test_gen_hex("future-bg-gen");
        let expected_revs = alloc::collections::BTreeMap::new();
        let required = [RisingTideProvenanceClass::CrossHostLive];

        let mut future_bg = HardwareBreakGlass {
            schema: alloc::string::String::from(RISING_TIDE_BREAK_GLASS_SCHEMA),
            candidate_generation_blake3: generation.clone(),
            approver_kind: alloc::string::String::from("yubikey-piv"),
            reason: alloc::string::String::from("scheduled emergency window"),
            non_claims: alloc::vec![alloc::string::String::from("not yet valid")],
            issued_at_unix_secs: 2000,
            expires_at_unix_secs: 3000,
            signer_key_id: alloc::string::String::new(),
            signature_hex: alloc::string::String::new(),
        };
        future_bg.sign_with_key(&bg_key).expect("sign future break-glass");

        // now_unix_secs < issued_at_unix_secs -> rejected fail-closed.
        let deny_future = evaluate_world_promotion(
            &generation,
            &expected_revs,
            &required,
            &[],
            1999,
            Some(future_bg.clone()),
            &trusted,
        );
        assert!(!deny_future.allowed);
        assert_eq!(deny_future.decision, PromotionDecision::Deny);
        assert!(deny_future.reasons.iter().any(|reason| reason.contains("not yet valid")));

        // At exact issued_at_unix_secs -> allowed.
        let allow_at_issue =
            evaluate_world_promotion(&generation, &expected_revs, &required, &[], 2000, Some(future_bg), &trusted);
        assert!(allow_at_issue.allowed);
        assert_eq!(allow_at_issue.decision, PromotionDecision::AllowWithBreakGlass);
    }

    #[test]
    fn rising_tide_schedule_bridges_cleanly_to_durable_schedule_v1_and_enforces_capabilities() {
        let receipt_digest = test_gen_hex("rt-last-receipt");
        let rt = RisingTideSchedule {
            schema: alloc::string::String::from(RISING_TIDE_SCHEDULE_SCHEMA),
            schedule_id: alloc::string::String::from("rt-chaos-kvm"),
            profile: alloc::string::String::from("chaoscontrol-vm-matrix"),
            required_verify_kvm: true,
            required_arch: Some(alloc::string::String::from("x86_64")),
            interval_secs: 3600,
            generation_fence: 7,
            next_due_unix_secs: 10_000,
            last_claimed_by: Some(alloc::string::String::from("aspen2")),
            last_receipt_blake3: Some(receipt_digest.clone()),
        };

        // Zero lease TTL must be rejected fail-closed.
        assert!(matches!(
            rt.to_durable_schedule_v1(0, RisingTideCatchUpPolicy::RunLatestOnce, 3),
            Err(RisingTideError::InvalidSchedule(_))
        ));

        let durable = rt
            .to_durable_schedule_v1(600, RisingTideCatchUpPolicy::RunLatestOnce, 3)
            .expect("bridge to DurableScheduleV1");
        assert_eq!(durable.schema, RISING_TIDE_DURABLE_SCHEDULE_SCHEMA);
        assert_eq!(durable.fence_term, 3);
        assert_eq!(durable.fence_index, 7);
        assert!(durable.required_capabilities.contains("verify_kvm"));
        assert!(durable.required_capabilities.contains("arch:x86_64"));

        // Round-trip back to RisingTideSchedule is lossless.
        let roundtripped = RisingTideSchedule::from_durable_schedule_v1(&durable).expect("roundtrip back");
        assert_eq!(roundtripped, rt);

        // Host capability gating works through DurableScheduleV1::host_is_eligible.
        let non_kvm_host = HostCapabilityProfile {
            host: alloc::string::String::from("aspen3"),
            arch: alloc::string::String::from("x86_64"),
            verify_kvm: false,
            dev_kvm_present: false,
            lan_ip: None,
            generation_blake3: None,
        };
        assert_eq!(
            durable.host_is_eligible(&non_kvm_host, 10_000),
            Err(RisingTideError::ScheduleNotEligible {
                schedule_id: alloc::string::String::from("rt-chaos-kvm"),
                reason: ScheduleSkipReason::VerifyKvmDisabled,
            })
        );

        let kvm_host = HostCapabilityProfile {
            host: alloc::string::String::from("aspen2"),
            arch: alloc::string::String::from("x86_64"),
            verify_kvm: true,
            dev_kvm_present: true,
            lan_ip: None,
            generation_blake3: None,
        };
        assert!(durable.host_is_eligible(&kvm_host, 10_000).is_ok());
        assert!(matches!(durable.host_is_eligible(&kvm_host, 9_999), Err(RisingTideError::ScheduleNotDue { .. })));

        // B7: Unknown or misspelled capability strings MUST fail closed (never silently dropped).
        let mut unknown_cap = durable.clone();
        unknown_cap.required_capabilities.insert(alloc::string::String::from("gpu:h100"));
        assert!(matches!(
            RisingTideSchedule::from_durable_schedule_v1(&unknown_cap),
            Err(RisingTideError::InvalidSchedule(_))
        ));
        assert!(matches!(unknown_cap.host_is_eligible(&kvm_host, 10_000), Err(RisingTideError::InvalidSchedule(_))));

        let mut misspelled = durable;
        misspelled.required_capabilities.remove("verify_kvm");
        misspelled.required_capabilities.insert(alloc::string::String::from("verify-kvm"));
        assert!(matches!(misspelled.host_is_eligible(&kvm_host, 10_000), Err(RisingTideError::InvalidSchedule(_))));
    }
}
