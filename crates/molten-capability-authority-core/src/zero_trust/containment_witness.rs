//! Pure `#![no_std]` authority-gated policy witness for eBPF auto-containment cross-checked
//! against compile-time [`PROTECTED_RESCUE_ALLOWLIST`] (Zero-Trust `t10`).
//!
//! Guarantees that unauthenticated callers can NEVER rotate `pinned_rescue_digests` or activate
//! auto-containment policy updates, and that NO runtime policy update can remove, weaken, or
//! override ANY entry of [`PROTECTED_RESCUE_ALLOWLIST`].

/// Canonical schema tag for [`AutoContainmentPolicyAdmissionReceipt`].
pub const AUTO_CONTAINMENT_POLICY_RECEIPT_SCHEMA: &str = "molten.authority.ebpf-auto-containment-policy-witness.v1";
/// Required capability ability string for admitting or rotating auto-containment policies.
pub const CONTAINMENT_POLICY_AUTHORITY_ABILITY: &str = "ebpf-auto-containment-policy";
/// Hard SLO ceiling (ms) for mid-stream capability revocation over `molten/observe/1`.
pub const MAX_CONTAINMENT_REVOCATION_SLO_MS: u64 = 100;
/// Maximum byte length of an immutable `/nix/store/...` rescue binary path.
pub const MAX_RESCUE_STORE_PATH_BYTES: usize = 512;

const NIX_STORE_PREFIX: &str = "/nix/store/";

/// Unit-name matching discipline mirroring `molten-service-fsm-core::auto_containment`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProtectedRescueUnitMatch {
    Exact(&'static str),
    Prefix(&'static str),
}

/// Compile-time non-overridable protected rescue allowlist rule mirrored in
/// `molten-capability-authority-core` so authority policy admission enforces rescue invariance
/// with zero crate cycles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtectedRescueAllowlistEntry {
    pub rescue_id: &'static str,
    pub unit_match: ProtectedRescueUnitMatch,
    pub cgroup_prefix: &'static str,
    pub required_store_prefix: &'static str,
    pub required_store_binary_suffix: &'static str,
}

/// Compile-time, non-overridable protected rescue allowlist unconditionally exempting
/// `onixos-rescue-iroh`, local serial/TTY consoles, and break-glass local recovery binaries.
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
pub const PROTECTED_RESCUE_ALLOWLIST: &[ProtectedRescueAllowlistEntry] = &[
    ProtectedRescueAllowlistEntry {
        rescue_id: "onixos-rescue-iroh",
        unit_match: ProtectedRescueUnitMatch::Exact("onixos-rescue-iroh.service"),
        cgroup_prefix: "system.slice/onixos-rescue-iroh.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/onixos-rescue-iroh",
    },
    ProtectedRescueAllowlistEntry {
        rescue_id: "local-serial-getty",
        unit_match: ProtectedRescueUnitMatch::Prefix("serial-getty@"),
        cgroup_prefix: "system.slice/system-serial\\x2dgetty.slice",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/sbin/agetty",
    },
    ProtectedRescueAllowlistEntry {
        rescue_id: "local-tty-getty",
        unit_match: ProtectedRescueUnitMatch::Prefix("getty@tty"),
        cgroup_prefix: "system.slice/system-getty.slice",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/sbin/agetty",
    },
    ProtectedRescueAllowlistEntry {
        rescue_id: "local-emergency-console",
        unit_match: ProtectedRescueUnitMatch::Exact("emergency.service"),
        cgroup_prefix: "system.slice/emergency.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/sh",
    },
    ProtectedRescueAllowlistEntry {
        rescue_id: "local-rescue-console",
        unit_match: ProtectedRescueUnitMatch::Exact("rescue.service"),
        cgroup_prefix: "system.slice/rescue.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/sh",
    },
    ProtectedRescueAllowlistEntry {
        rescue_id: "aspen-break-glass-recovery",
        unit_match: ProtectedRescueUnitMatch::Exact("aspen-break-glass-recovery.service"),
        cgroup_prefix: "system.slice/aspen-break-glass-recovery.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/aspen-break-glass-recovery",
    },
    ProtectedRescueAllowlistEntry {
        rescue_id: "aspen-console-hardware-recovery",
        unit_match: ProtectedRescueUnitMatch::Exact("aspen-console-hardware-recovery.service"),
        cgroup_prefix: "system.slice/aspen-console-hardware-recovery.service",
        required_store_prefix: NIX_STORE_PREFIX,
        required_store_binary_suffix: "/bin/aspen-console-hardware-recovery",
    },
];

/// Generation-pinned immutable `/nix/store/...` rescue binary digest submitted in a policy update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedRescueDigestBinding {
    pub rescue_id: alloc::string::String,
    pub immutable_store_path: alloc::string::String,
    pub binary_digest_ref: alloc::string::String,
}

/// Authority-gated request to admit an eBPF auto-containment policy update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoContainmentPolicyAuthorityRequest {
    pub policy_ref: alloc::string::String,
    pub is_enabled: bool,
    pub forbids_bpf_loader_mutation: bool,
    pub is_override_builtin_rescue_requested: bool,
    pub requested_allowlist_removals: alloc::vec::Vec<alloc::string::String>,
    pub pinned_rescue_digests: alloc::vec::Vec<PinnedRescueDigestBinding>,
    pub revocation_slo_ms: u64,
    pub granted_at_secs: u64,
    pub expires_at_secs: u64,
    pub authority_proofset: crate::credential::tokens::CapabilityProofset,
    pub authority_request: crate::credential::tokens::CapabilityRequest,
}

impl AutoContainmentPolicyAuthorityRequest {
    /// Deterministic canonical `blake3:` digest of the policy update payload bound by hardware
    /// attestation.
    #[must_use]
    pub fn canonical_policy_update_digest_ref(&self) -> alloc::string::String {
        let pins = self
            .pinned_rescue_digests
            .iter()
            .map(|p| {
                molten_preserves_core::build::record("pinned-rescue", alloc::vec![
                    molten_preserves_core::build::string(&p.rescue_id),
                    molten_preserves_core::build::string(&p.immutable_store_path),
                    molten_preserves_core::build::string(&p.binary_digest_ref),
                ])
            })
            .collect();
        let value = molten_preserves_core::build::record("auto-containment-policy-update-v1", alloc::vec![
            molten_preserves_core::build::record("policy-ref", alloc::vec![molten_preserves_core::build::string(
                &self.policy_ref
            )]),
            molten_preserves_core::build::record("enabled", alloc::vec![molten_preserves_core::build::bool_value(
                self.is_enabled
            )]),
            molten_preserves_core::build::record("forbids-bpf-loader-mutation", alloc::vec![
                molten_preserves_core::build::bool_value(self.forbids_bpf_loader_mutation)
            ]),
            molten_preserves_core::build::record("revocation-slo-ms", alloc::vec![
                molten_preserves_core::build::u64_value(self.revocation_slo_ms)
            ]),
            molten_preserves_core::build::record("granted-at-secs", alloc::vec![
                molten_preserves_core::build::u64_value(self.granted_at_secs)
            ]),
            molten_preserves_core::build::record("expires-at-secs", alloc::vec![
                molten_preserves_core::build::u64_value(self.expires_at_secs)
            ]),
            molten_preserves_core::build::record("pinned-rescue-digests", alloc::vec![
                molten_preserves_core::build::sequence(pins)
            ]),
        ]);
        molten_preserves_core::build::canonical_hash(&value)
    }
}

/// Exact typed denial reasons for [`admit_auto_containment_policy_authority`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContainmentAuthorityWitnessError {
    InvalidPolicyRef,
    BpfLoaderMutationForbidden,
    ProtectedRescueInvariantViolation,
    InvalidRevocationSlo,
    DuplicatePinnedRescueEntry,
    UnknownOrInvalidPinnedRescueDigest,
    MissingPinnedRescueEntry(&'static str),
    InvalidAuthorityGrantWindow,
    AuthorityGrantTtlExceedsCeiling,
    WrongCapabilityAbility,
    CapabilityProofsetDenied(alloc::vec::Vec<alloc::string::String>),
    MissingHardwareAttestationWitness,
    HardwareAttestationDigestMismatch,
    HardwareAttestationStaleOrFuture,
    AuthorityKernel(crate::denial::AuthorityError),
}

impl From<crate::denial::AuthorityError> for ContainmentAuthorityWitnessError {
    fn from(err: crate::denial::AuthorityError) -> Self {
        Self::AuthorityKernel(err)
    }
}

impl core::fmt::Display for ContainmentAuthorityWitnessError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidPolicyRef => f.write_str("policy_ref must be a canonical blake3 ref"),
            Self::BpfLoaderMutationForbidden => {
                f.write_str("auto-containment policy must preserve forbids_bpf_loader_mutation=true")
            }
            Self::ProtectedRescueInvariantViolation => {
                f.write_str("runtime policy update cannot override, weaken, or strip PROTECTED_RESCUE_ALLOWLIST")
            }
            Self::InvalidRevocationSlo => f.write_str("revocation_slo_ms must be within 1..=100ms"),
            Self::DuplicatePinnedRescueEntry => f.write_str("duplicate rescue_id in pinned_rescue_digests"),
            Self::UnknownOrInvalidPinnedRescueDigest => f.write_str("unknown rescue_id or invalid binary_digest_ref"),
            Self::MissingPinnedRescueEntry(id) => {
                write!(f, "missing immutable /nix/store pinned digest for protected rescue entry `{id}`")
            }
            Self::InvalidAuthorityGrantWindow => f.write_str("auto-containment authority grant window is invalid"),
            Self::AuthorityGrantTtlExceedsCeiling => {
                f.write_str("auto-containment authority grant TTL exceeds <= 900s ephemeral ceiling")
            }
            Self::WrongCapabilityAbility => {
                f.write_str("authority_request.ability must equal `ebpf-auto-containment-policy`")
            }
            Self::CapabilityProofsetDenied(diags) => {
                write!(f, "capability proofset denied auto-containment policy admission: {}", diags.join("; "))
            }
            Self::MissingHardwareAttestationWitness => {
                f.write_str("auto-containment policy admission requires a verified hardware attestation witness")
            }
            Self::HardwareAttestationDigestMismatch => {
                f.write_str("hardware attestation witness does not match policy update digest")
            }
            Self::HardwareAttestationStaleOrFuture => {
                f.write_str("hardware attestation witness is stale or future-dated")
            }
            Self::AuthorityKernel(err) => core::fmt::Display::fmt(err, f),
        }
    }
}

impl core::error::Error for ContainmentAuthorityWitnessError {}

/// Canonical Preserves receipt emitted upon verified auto-containment policy authority admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoContainmentPolicyAdmissionReceipt {
    pub schema: alloc::string::String,
    pub policy_ref: alloc::string::String,
    pub holder_ref: alloc::string::String,
    pub capability_receipt_ref: alloc::string::String,
    pub attestation_digest_ref: alloc::string::String,
    pub revocation_slo_ms: u64,
    pub expires_at_secs: u64,
    pub value: molten_preserves_core::model::PackedValue,
    pub receipt_ref: alloc::string::String,
}

/// Non-constructible proof witness certifying that an eBPF auto-containment policy update (and its
/// `pinned_rescue_digests`) was explicitly admitted by `molten-capability-authority-core` with
/// verified capability proofset + hardware attestation and satisfies
/// [`PROTECTED_RESCUE_ALLOWLIST`].
///
/// ```compile_fail
/// use molten_capability_authority_core::zero_trust::AutoContainmentPolicyAuthorityWitness;
///
/// fn try_parse<T: core::str::FromStr>(raw: &str) -> Result<T, T::Err> {
///     raw.parse()
/// }
/// let _ = try_parse::<AutoContainmentPolicyAuthorityWitness>("forged");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoContainmentPolicyAuthorityWitness {
    policy_ref: alloc::string::String,
    holder_ref: alloc::string::String,
    capability_receipt_ref: alloc::string::String,
    attestation_digest_ref: alloc::string::String,
    is_enabled: bool,
    forbids_bpf_loader_mutation: bool,
    revocation_slo_ms: u64,
    granted_at_secs: u64,
    expires_at_secs: u64,
    pinned_rescue_digests: alloc::vec::Vec<PinnedRescueDigestBinding>,
    witness_ref: alloc::string::String,
}

impl AutoContainmentPolicyAuthorityWitness {
    #[must_use]
    pub fn policy_ref(&self) -> &str {
        &self.policy_ref
    }

    #[must_use]
    pub fn holder_ref(&self) -> &str {
        &self.holder_ref
    }

    #[must_use]
    pub fn capability_receipt_ref(&self) -> &str {
        &self.capability_receipt_ref
    }

    #[must_use]
    pub fn attestation_digest_ref(&self) -> &str {
        &self.attestation_digest_ref
    }

    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.is_enabled
    }

    #[must_use]
    pub const fn forbids_bpf_loader_mutation(&self) -> bool {
        self.forbids_bpf_loader_mutation
    }

    #[must_use]
    pub const fn revocation_slo_ms(&self) -> u64 {
        self.revocation_slo_ms
    }

    #[must_use]
    pub const fn granted_at_secs(&self) -> u64 {
        self.granted_at_secs
    }

    #[must_use]
    pub const fn expires_at_secs(&self) -> u64 {
        self.expires_at_secs
    }

    #[must_use]
    pub fn pinned_rescue_digests(&self) -> &[PinnedRescueDigestBinding] {
        &self.pinned_rescue_digests
    }

    #[must_use]
    pub fn witness_ref(&self) -> &str {
        &self.witness_ref
    }

    #[must_use]
    pub const fn is_valid_at(&self, now_secs: u64) -> bool {
        now_secs >= self.granted_at_secs && now_secs < self.expires_at_secs
    }
}

/// Validates capability authority, hardware attestation, read-only eBPF boundary, and compile-time
/// [`PROTECTED_RESCUE_ALLOWLIST`] completeness, minting [`AutoContainmentPolicyAuthorityWitness`].
// r[impl linux_ebpf_observability.continuous_auto_containment_capsule]
// r[impl linux_ebpf_observability.protected_rescue_allowlist]
pub fn admit_auto_containment_policy_authority(
    request: &AutoContainmentPolicyAuthorityRequest,
    attestation: Option<&super::attestation::VerifiedHardwareAttestationWitness>,
    now_secs: u64,
) -> core::result::Result<
    (AutoContainmentPolicyAuthorityWitness, AutoContainmentPolicyAdmissionReceipt),
    ContainmentAuthorityWitnessError,
> {
    validate_policy_invariants(request, now_secs)?;
    if request.authority_request.ability != CONTAINMENT_POLICY_AUTHORITY_ABILITY {
        return Err(ContainmentAuthorityWitnessError::WrongCapabilityAbility);
    }

    let cap_receipt =
        crate::credential::tokens::admit_capability(&request.authority_proofset, &request.authority_request)?;
    if cap_receipt.decision != crate::credential::tokens::DECISION_PASS {
        return Err(ContainmentAuthorityWitnessError::CapabilityProofsetDenied(cap_receipt.diagnostics));
    }

    let Some(hw_witness) = attestation else {
        return Err(ContainmentAuthorityWitnessError::MissingHardwareAttestationWitness);
    };
    let expected_digest = request.canonical_policy_update_digest_ref();
    if !hw_witness.matches_request_digest(&expected_digest) {
        return Err(ContainmentAuthorityWitnessError::HardwareAttestationDigestMismatch);
    }
    if !hw_witness.is_fresh_at(now_secs) {
        return Err(ContainmentAuthorityWitnessError::HardwareAttestationStaleOrFuture);
    }

    let value = build_admission_value(request, &cap_receipt.receipt_ref, hw_witness.attestation_digest_ref());
    let witness_ref = molten_preserves_core::build::canonical_hash(&value);

    let witness = AutoContainmentPolicyAuthorityWitness {
        policy_ref: request.policy_ref.clone(),
        holder_ref: request.authority_request.holder_ref.clone(),
        capability_receipt_ref: cap_receipt.receipt_ref.clone(),
        attestation_digest_ref: alloc::string::String::from(hw_witness.attestation_digest_ref()),
        is_enabled: request.is_enabled,
        forbids_bpf_loader_mutation: true,
        revocation_slo_ms: request.revocation_slo_ms,
        granted_at_secs: request.granted_at_secs,
        expires_at_secs: request.expires_at_secs,
        pinned_rescue_digests: request.pinned_rescue_digests.clone(),
        witness_ref: witness_ref.clone(),
    };
    let receipt = AutoContainmentPolicyAdmissionReceipt {
        schema: alloc::string::String::from(AUTO_CONTAINMENT_POLICY_RECEIPT_SCHEMA),
        policy_ref: request.policy_ref.clone(),
        holder_ref: request.authority_request.holder_ref.clone(),
        capability_receipt_ref: cap_receipt.receipt_ref,
        attestation_digest_ref: alloc::string::String::from(hw_witness.attestation_digest_ref()),
        revocation_slo_ms: request.revocation_slo_ms,
        expires_at_secs: request.expires_at_secs,
        value,
        receipt_ref: witness_ref,
    };
    Ok((witness, receipt))
}

fn build_admission_value(
    request: &AutoContainmentPolicyAuthorityRequest,
    capability_receipt_ref: &str,
    attestation_digest_ref: &str,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("auto-containment-policy-authority-witness-v1", alloc::vec![
        molten_preserves_core::build::string(AUTO_CONTAINMENT_POLICY_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("policy-ref", alloc::vec![molten_preserves_core::build::string(
            &request.policy_ref
        )]),
        molten_preserves_core::build::record("holder-ref", alloc::vec![molten_preserves_core::build::string(
            &request.authority_request.holder_ref
        )]),
        molten_preserves_core::build::record("capability-receipt-ref", alloc::vec![
            molten_preserves_core::build::string(capability_receipt_ref)
        ]),
        molten_preserves_core::build::record("attestation-digest-ref", alloc::vec![
            molten_preserves_core::build::string(attestation_digest_ref)
        ]),
        molten_preserves_core::build::record("forbids-bpf-loader-mutation", alloc::vec![
            molten_preserves_core::build::bool_value(true)
        ]),
        molten_preserves_core::build::record("revocation-slo-ms", alloc::vec![
            molten_preserves_core::build::u64_value(request.revocation_slo_ms)
        ]),
        molten_preserves_core::build::record("expires-at-secs", alloc::vec![molten_preserves_core::build::u64_value(
            request.expires_at_secs
        )]),
    ])
}

fn validate_policy_invariants(
    request: &AutoContainmentPolicyAuthorityRequest,
    now_secs: u64,
) -> core::result::Result<(), ContainmentAuthorityWitnessError> {
    if molten_preserves_core::identity::validate_ref(&request.policy_ref).is_err() {
        return Err(ContainmentAuthorityWitnessError::InvalidPolicyRef);
    }
    if !request.forbids_bpf_loader_mutation {
        return Err(ContainmentAuthorityWitnessError::BpfLoaderMutationForbidden);
    }
    if request.revocation_slo_ms == 0 || request.revocation_slo_ms > MAX_CONTAINMENT_REVOCATION_SLO_MS {
        return Err(ContainmentAuthorityWitnessError::InvalidRevocationSlo);
    }
    if request.expires_at_secs <= request.granted_at_secs
        || now_secs < request.granted_at_secs
        || now_secs >= request.expires_at_secs
    {
        return Err(ContainmentAuthorityWitnessError::InvalidAuthorityGrantWindow);
    }
    if request.expires_at_secs.saturating_sub(request.granted_at_secs)
        > super::attestation::MAX_EPHEMERAL_LEASE_TTL_SECS
    {
        return Err(ContainmentAuthorityWitnessError::AuthorityGrantTtlExceedsCeiling);
    }
    if request.is_override_builtin_rescue_requested {
        return Err(ContainmentAuthorityWitnessError::ProtectedRescueInvariantViolation);
    }
    for removal in &request.requested_allowlist_removals {
        if removal_targets_protected_rescue(removal) {
            return Err(ContainmentAuthorityWitnessError::ProtectedRescueInvariantViolation);
        }
    }
    validate_pinned_rescue_digests(&request.pinned_rescue_digests)
}

fn validate_pinned_rescue_digests(
    pins: &[PinnedRescueDigestBinding],
) -> core::result::Result<(), ContainmentAuthorityWitnessError> {
    let mut seen = alloc::collections::BTreeSet::new();
    for pin in pins {
        if !seen.insert(pin.rescue_id.as_str()) {
            return Err(ContainmentAuthorityWitnessError::DuplicatePinnedRescueEntry);
        }
        let Some(entry) = PROTECTED_RESCUE_ALLOWLIST.iter().find(|e| e.rescue_id == pin.rescue_id) else {
            return Err(ContainmentAuthorityWitnessError::UnknownOrInvalidPinnedRescueDigest);
        };
        if molten_preserves_core::identity::validate_ref(&pin.binary_digest_ref).is_err() {
            return Err(ContainmentAuthorityWitnessError::UnknownOrInvalidPinnedRescueDigest);
        }
        if !is_clean_immutable_store_binary(
            &pin.immutable_store_path,
            entry.required_store_prefix,
            entry.required_store_binary_suffix,
        ) {
            return Err(ContainmentAuthorityWitnessError::ProtectedRescueInvariantViolation);
        }
    }
    for required in PROTECTED_RESCUE_ALLOWLIST {
        if !seen.contains(required.rescue_id) {
            return Err(ContainmentAuthorityWitnessError::MissingPinnedRescueEntry(required.rescue_id));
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
                ProtectedRescueUnitMatch::Exact(name) => {
                    trimmed == name || trimmed == name.trim_end_matches(".service")
                }
                ProtectedRescueUnitMatch::Prefix(prefix) => trimmed.starts_with(prefix) || prefix.starts_with(trimmed),
            }
    })
}

fn is_clean_immutable_store_binary(path: &str, required_prefix: &str, required_suffix: &str) -> bool {
    let Some(rest) = path.strip_prefix(required_prefix) else {
        return false;
    };
    if rest.is_empty()
        || path.len() > MAX_RESCUE_STORE_PATH_BYTES
        || path.contains("//")
        || path.contains('\0')
        || path.bytes().any(|b| b.is_ascii_control())
        || !path.ends_with(required_suffix)
    {
        return false;
    }
    rest.split('/').all(|seg| !seg.is_empty() && seg != "." && seg != "..")
}
