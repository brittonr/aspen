//! Measured UKI / TPM2 boot-hash attestation policy for Aspen Vault secret fetches.
//!
//! Maps logical machine slugs (`machine_id`) to lists of approved 64-character lowercase hex
//! BLAKE3 UKI digests (matching OnixOS `UkiGeneration.uki_blake3`). When a machine has approved UKI
//! hashes configured or `require_uki_attestation == true`, secret fetches MUST present a matching
//! `measured_uki_blake3`; missing, malformed, conflicting, or unapproved digests fail closed.

/// Exact character length of a lowercase hex-encoded BLAKE3 UKI digest.
pub const UKI_BLAKE3_HEX_LEN: usize = 64;

/// Maximum number of machines configured in one [`ApprovedUkiPolicy`].
pub const MAX_APPROVED_UKI_MACHINES: u64 = crate::policy::MAX_ACL_ENTRIES;

/// Maximum number of approved UKI generations retained per machine.
pub const MAX_APPROVED_UKIS_PER_MACHINE: u64 = 64;

/// Validated 64-character lowercase hex BLAKE3 digest of an approved Unified Kernel Image (UKI).
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(Ord)]
#[derive(PartialEq)]
#[derive(PartialOrd)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(transparent)]
pub struct ApprovedUkiHash(alloc::string::String);

impl ApprovedUkiHash {
    /// Parse and validate a 64-character lowercase hex BLAKE3 UKI digest.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if `raw` is not 64 lowercase hex
    /// characters.
    pub fn parse(raw: &str) -> core::result::Result<Self, crate::identity::SecretError> {
        let _decoded = crate::identity::encoding::decode_lower_hex_32(
            raw,
            crate::identity::FieldName("measured UKI BLAKE3 digest"),
        )?;
        Ok(Self(alloc::string::String::from(raw)))
    }

    /// Validate that this hash is an exact 64-character lowercase hex BLAKE3 digest.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if malformed.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        let _decoded = crate::identity::encoding::decode_lower_hex_32(
            &self.0,
            crate::identity::FieldName("approved UKI BLAKE3 digest"),
        )?;
        Ok(())
    }

    /// Borrow the 64-character lowercase hex digest string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl core::fmt::Display for ApprovedUkiHash {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Successful evaluation outcome of [`ApprovedUkiPolicy::verify`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub enum UkiAttestationOutcome {
    /// No UKI attestation requirement applies to this machine (`require_uki_attestation == false`
    /// and machine is not enrolled in the policy map).
    NotRequired,
    /// Presented `measured_uki_blake3` matched an approved UKI digest for this machine.
    Verified { measured_uki_blake3: ApprovedUkiHash },
}

/// Fail-closed denial reason returned by [`ApprovedUkiPolicy::verify`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[octet::sealed_enum]
pub enum UkiAttestationDenial {
    MissingMeasurement { machine: alloc::string::String },
    MalformedDigest { machine: alloc::string::String },
    NoApprovedUkiForMachine { machine: alloc::string::String },
    UnapprovedUkiHash { machine: alloc::string::String },
    MeasurementConflict { machine: alloc::string::String },
}

impl UkiAttestationDenial {
    /// Stable machine-readable audit reason recorded on `SecretAuditAction::UkiAttestationDenied`.
    #[must_use]
    pub const fn reason_code(&self) -> &'static str {
        match self {
            Self::MissingMeasurement { .. } => "uki_measurement_missing",
            Self::MalformedDigest { .. } => "uki_measurement_malformed",
            Self::NoApprovedUkiForMachine { .. } => "uki_no_approved_hashes",
            Self::UnapprovedUkiHash { .. } => "uki_hash_not_approved",
            Self::MeasurementConflict { .. } => "uki_measurement_conflict",
        }
    }
}

impl core::fmt::Display for UkiAttestationDenial {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::MissingMeasurement { machine } => {
                write!(f, "measured UKI BLAKE3 digest is required for machine `{machine}`")
            }
            Self::MalformedDigest { machine } => {
                write!(f, "measured UKI BLAKE3 digest for machine `{machine}` must be 64 lowercase hex characters")
            }
            Self::NoApprovedUkiForMachine { machine } => {
                write!(f, "machine `{machine}` has no approved UKI digests configured")
            }
            Self::UnapprovedUkiHash { machine } => {
                write!(f, "measured UKI BLAKE3 digest is not in the approved list for machine `{machine}`")
            }
            Self::MeasurementConflict { machine } => {
                write!(
                    f,
                    "conflicting measured UKI BLAKE3 digests presented in header and body for machine `{machine}`"
                )
            }
        }
    }
}

/// Measured UKI boot-hash attestation policy mapping `machine_id -> Vec<ApprovedUkiHash>`.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Default)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovedUkiPolicy {
    /// When `true`, EVERY machine must present an approved measured UKI digest (machines missing
    /// from [`Self::machines`] fail closed). When `false`, only machines present in
    /// [`Self::machines`] must present a matching UKI digest.
    #[serde(default)]
    pub require_uki_attestation: bool,
    /// Per-machine allowlist of approved 64-char lowercase hex BLAKE3 UKI digests.
    #[serde(default = "empty_approved_machines")]
    pub machines: alloc::collections::BTreeMap<alloc::string::String, alloc::vec::Vec<ApprovedUkiHash>>,
}

const fn empty_approved_machines()
-> alloc::collections::BTreeMap<alloc::string::String, alloc::vec::Vec<ApprovedUkiHash>> {
    alloc::collections::BTreeMap::new()
}

/// Global enforcement mode for [`ApprovedUkiPolicy`].
#[octet::sealed_enum]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttestationEnforcement {
    Required,
    Permissive,
}

impl ApprovedUkiPolicy {
    /// Create an empty UKI policy with explicit global enforcement mode.
    #[must_use]
    pub const fn new(enforcement: AttestationEnforcement) -> Self {
        Self {
            require_uki_attestation: matches!(enforcement, AttestationEnforcement::Required),
            machines: alloc::collections::BTreeMap::new(),
        }
    }

    /// Add one approved UKI digest for `machine_id` (idempotent on duplicates).
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] if `machine_id`, `digest`, or policy
    /// capacity bounds are violated.
    pub fn approve_machine_uki(
        &mut self,
        machine_id: impl Into<alloc::string::String>,
        digest: ApprovedUkiHash,
    ) -> core::result::Result<(), crate::identity::SecretError> {
        let machine = machine_id.into();
        crate::identity::validate_slug(crate::identity::FieldName("uki_policy.machine"), &machine)?;
        digest.validate()?;
        if !self.machines.contains_key(&machine) && (self.machines.len() as u64) >= MAX_APPROVED_UKI_MACHINES {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "uki policy cannot exceed {MAX_APPROVED_UKI_MACHINES} machines"
            )));
        }
        let list = self.machines.entry(machine).or_default();
        if list.iter().any(|existing| existing == &digest) {
            return Ok(());
        }
        if (list.len() as u64) >= MAX_APPROVED_UKIS_PER_MACHINE {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "uki policy cannot exceed {MAX_APPROVED_UKIS_PER_MACHINE} approved digests per machine"
            )));
        }
        list.push(digest);
        debug_assert!(!list.is_empty());
        debug_assert!((list.len() as u64) <= MAX_APPROVED_UKIS_PER_MACHINE);
        Ok(())
    }

    /// Validate all machine slugs, digest formats, and capacity bounds in this policy.
    ///
    /// # Errors
    /// Returns [`crate::identity::SecretError::Validation`] on any malformed slug, digest, or
    /// exceeded bound.
    pub fn validate(&self) -> core::result::Result<(), crate::identity::SecretError> {
        if (self.machines.len() as u64) > MAX_APPROVED_UKI_MACHINES {
            return Err(crate::identity::SecretError::validation(alloc::format!(
                "uki policy exceeds maximum of {MAX_APPROVED_UKI_MACHINES} machines"
            )));
        }
        for (machine, digests) in &self.machines {
            crate::identity::validate_slug(crate::identity::FieldName("uki_policy.machine"), machine)?;
            if (digests.len() as u64) > MAX_APPROVED_UKIS_PER_MACHINE {
                return Err(crate::identity::SecretError::validation(alloc::format!(
                    "uki policy for machine `{machine}` exceeds maximum of {MAX_APPROVED_UKIS_PER_MACHINE} digests"
                )));
            }
            for digest in digests {
                digest.validate()?;
            }
        }
        Ok(())
    }

    /// True if secret fetches from `machine_id` must pass measured UKI attestation.
    #[must_use]
    pub fn requires_attestation_for(&self, machine_id: &str) -> bool {
        self.require_uki_attestation || self.machines.contains_key(machine_id)
    }

    /// Verify a presented `measured_uki_blake3` measurement for `machine_id` against this policy.
    ///
    /// Backwards-compatible when `!self.requires_attestation_for(machine_id)` and no digest is
    /// presented. Fails closed whenever attestation is required and the digest is missing,
    /// malformed, or not in the machine's approved UKI list.
    ///
    /// # Errors
    /// Returns [`UkiAttestationDenial`] if verification fails.
    pub fn verify(
        &self,
        machine_id: &str,
        measured_uki_blake3: Option<&str>,
    ) -> core::result::Result<UkiAttestationOutcome, UkiAttestationDenial> {
        let is_required = self.requires_attestation_for(machine_id);
        let Some(raw_measured) = measured_uki_blake3.map(str::trim).filter(|s| !s.is_empty()) else {
            if is_required {
                return Err(UkiAttestationDenial::MissingMeasurement {
                    machine: alloc::string::String::from(machine_id),
                });
            }
            return Ok(UkiAttestationOutcome::NotRequired);
        };

        let Ok(parsed) = ApprovedUkiHash::parse(raw_measured) else {
            return Err(UkiAttestationDenial::MalformedDigest {
                machine: alloc::string::String::from(machine_id),
            });
        };

        if !is_required {
            return Ok(UkiAttestationOutcome::NotRequired);
        }

        let Some(approved_list) = self.machines.get(machine_id).filter(|list| !list.is_empty()) else {
            return Err(UkiAttestationDenial::NoApprovedUkiForMachine {
                machine: alloc::string::String::from(machine_id),
            });
        };

        let mut matched = 0_u8;
        for approved in approved_list {
            if crate::identity::encoding::ct_eq_str([approved.as_str(), parsed.as_str()]) {
                matched |= 1;
            }
        }
        debug_assert!(is_required);
        debug_assert!(!approved_list.is_empty());
        if matched != 0 {
            Ok(UkiAttestationOutcome::Verified {
                measured_uki_blake3: parsed,
            })
        } else {
            Err(UkiAttestationDenial::UnapprovedUkiHash {
                machine: alloc::string::String::from(machine_id),
            })
        }
    }
}
