//! Signed, content-addressed Rising-Tide provenance receipts and provenance/status vocabulary.
// pqc-interop-quarantine: Rising-Tide v1 Ed25519 receipt verification interop pending ML-DSA-87
// receipt v2 migration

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
#[octet::sealed_enum]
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
    type Err = super::RisingTideError;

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
            other => {
                Err(super::RisingTideError::ParseError(alloc::format!("unknown RisingTideProvenanceClass `{other}`")))
            }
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
#[octet::sealed_enum]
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
    type Err = super::RisingTideError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.trim() {
            "verified" | "Verified" => Ok(Self::Verified),
            "failed" | "Failed" => Ok(Self::Failed),
            "not_applicable" | "not-applicable" | "NotApplicable" => Ok(Self::NotApplicable),
            other => Err(super::RisingTideError::ParseError(alloc::format!("unknown RisingTideStatus `{other}`"))),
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
        buf.extend_from_slice(super::RISING_TIDE_RECEIPT_SIGNING_DOMAIN);
        buf = super::crypto::push_len_prefixed_str(buf, &self.schema);
        buf = super::crypto::push_len_prefixed_str(buf, &self.repo);
        buf = super::crypto::push_len_prefixed_str(buf, &self.git_rev);
        buf = super::crypto::push_len_prefixed_str(buf, &self.host);
        buf = super::crypto::push_len_prefixed_str(buf, &self.arch);
        buf = super::crypto::push_len_prefixed_str(buf, &self.generation_blake3);
        buf = super::crypto::push_len_prefixed_str(buf, self.provenance_class.as_str());
        buf = super::crypto::push_len_prefixed_str(buf, self.status.as_str());
        buf = super::crypto::push_opt_str(buf, self.profile.as_deref());
        buf = super::crypto::push_opt_str(buf, self.replay_digest_blake3.as_deref());
        buf = super::crypto::push_opt_str(buf, self.guest_image_closure_digest.as_deref());
        buf = super::crypto::push_str_slice(buf, &self.non_claims);
        buf.extend_from_slice(&self.recorded_at_unix_secs.to_le_bytes());
        buf.extend_from_slice(&self.fabric_logical_tick.to_le_bytes());
        buf.extend_from_slice(&self.ttl_secs.to_le_bytes());
        let buf = super::crypto::push_len_prefixed_str(buf, &self.signer_key_id);
        debug_assert!(buf.starts_with(super::RISING_TIDE_RECEIPT_SIGNING_DOMAIN));
        debug_assert!(buf.len() > super::RISING_TIDE_RECEIPT_SIGNING_DOMAIN.len());
        buf
    }

    /// Content-addressed BLAKE3 receipt identifier (64 lowercase hex chars), covering the full
    /// canonical signing payload and signature.
    pub fn receipt_blake3(&self) -> alloc::string::String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(super::RISING_TIDE_RECEIPT_ID_DOMAIN);
        let payload = self.canonical_signing_payload();
        hasher.update(&(payload.len() as u64).to_le_bytes());
        hasher.update(&payload);
        hasher.update(&(self.signature_hex.len() as u64).to_le_bytes());
        hasher.update(self.signature_hex.as_bytes());
        alloc::string::String::from(hasher.finalize().to_hex().as_str())
    }

    /// Validates all structural invariants (schema, non-empty fields, canonical BLAKE3 digests,
    /// and non-empty `non_claims`).
    pub fn validate_fields(&self) -> Result<(), super::RisingTideError> {
        if self.schema != super::RISING_TIDE_RECEIPT_SCHEMA {
            return Err(super::RisingTideError::InvalidSchema {
                expected: super::RISING_TIDE_RECEIPT_SCHEMA,
                actual: self.schema.clone(),
            });
        }
        super::crypto::require_non_empty(&self.repo, molten_preserves_core::view::FieldLabel("repo"))?;
        super::crypto::require_non_empty(&self.git_rev, molten_preserves_core::view::FieldLabel("git_rev"))?;
        super::crypto::require_non_empty(&self.host, molten_preserves_core::view::FieldLabel("host"))?;
        super::crypto::require_non_empty(&self.arch, molten_preserves_core::view::FieldLabel("arch"))?;
        super::crypto::validate_blake3_hex(
            &self.generation_blake3,
            molten_preserves_core::view::FieldLabel("generation_blake3"),
        )?;
        if let Some(profile) = self.profile.as_deref() {
            super::crypto::require_non_empty(profile, molten_preserves_core::view::FieldLabel("profile"))?;
        }
        if let Some(digest) = self.replay_digest_blake3.as_deref() {
            super::crypto::validate_blake3_hex(
                digest,
                molten_preserves_core::view::FieldLabel("replay_digest_blake3"),
            )?;
        }
        if let Some(digest) = self.guest_image_closure_digest.as_deref() {
            super::crypto::validate_blake3_hex(
                digest,
                molten_preserves_core::view::FieldLabel("guest_image_closure_digest"),
            )?;
        }
        super::crypto::validate_non_claims(&self.non_claims)?;
        super::crypto::require_non_empty(
            &self.signer_key_id,
            molten_preserves_core::view::FieldLabel("signer_key_id"),
        )?;
        debug_assert_eq!(self.schema, super::RISING_TIDE_RECEIPT_SCHEMA);
        debug_assert!(!self.non_claims.is_empty());
        Ok(())
    }

    /// Sets `signer_key_id` from `signing_key`, validates fields, and signs the canonical payload
    /// with Ed25519.
    pub fn sign_with_key(&mut self, signing_key: &ed25519_dalek::SigningKey) -> Result<(), super::RisingTideError> {
        self.signer_key_id = super::crypto::verifying_key_id(&signing_key.verifying_key());
        self.validate_fields()?;
        let payload = self.canonical_signing_payload();
        let signature = ed25519_dalek::Signer::sign(signing_key, &payload);
        self.signature_hex = super::crypto::encode_hex(&signature.to_bytes());
        Ok(())
    }

    /// Validates receipt fields, confirms `signer_key_id` matches `expected_key` in constant time,
    /// and strictly verifies the Ed25519 signature directly against the externally supplied
    /// `expected_key` (never verifying against the untrusted payload key).
    pub fn verify_signature_with_key(
        &self,
        expected_key: &ed25519_dalek::VerifyingKey,
    ) -> Result<(), super::RisingTideError> {
        self.validate_fields()?;
        let expected_key_id = super::crypto::verifying_key_id(expected_key);
        if !molten_preserves_core::kamacite_v2::constant_time_eq(
            self.signer_key_id.as_bytes(),
            expected_key_id.as_bytes(),
        ) {
            return Err(super::RisingTideError::UntrustedSigner(self.signer_key_id.clone()));
        }
        super::crypto::verify_ed25519_strict(expected_key, &self.canonical_signing_payload(), &self.signature_hex)
    }

    /// Returns `true` when `now_unix_secs` exceeds `recorded_at_unix_secs + ttl_secs`.
    pub fn is_ttl_expired(&self, now_unix_secs: u64) -> bool {
        now_unix_secs > self.recorded_at_unix_secs.saturating_add(self.ttl_secs)
    }
}
