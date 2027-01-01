/// One policy-relevant capability slice entry observed or required by a vat.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct VatCapabilitySliceEntry {
    pub capability_action: String,
    pub resource_scope: String,
    pub policy_rule_digest: String,
    pub revocation_epoch_digest: String,
}

impl VatCapabilitySliceEntry {
    /// Construct and validate a capability slice entry.
    pub fn new(
        capability_action: impl Into<String>,
        resource_scope: impl Into<String>,
        policy_rule_digest: impl Into<String>,
        revocation_epoch_digest: impl Into<String>,
    ) -> Result<Self, super::error::PolicyRebaseError> {
        let entry = Self {
            capability_action: capability_action.into(),
            resource_scope: resource_scope.into(),
            policy_rule_digest: policy_rule_digest.into(),
            revocation_epoch_digest: revocation_epoch_digest.into(),
        };
        entry.validate()?;
        Ok(entry)
    }

    /// Validate all text bounds and BLAKE3 digest invariants fail-closed.
    pub fn validate(&self) -> Result<(), super::error::PolicyRebaseError> {
        if !super::digest::is_bounded_ascii_text(&self.capability_action) {
            return Err(super::error::PolicyRebaseError::InvalidCapabilityEntry {
                field: "capability_action",
            });
        }
        if !super::digest::is_bounded_ascii_text(&self.resource_scope) {
            return Err(super::error::PolicyRebaseError::InvalidCapabilityEntry {
                field: "resource_scope",
            });
        }
        super::digest::validate_blake3_hex("policy_rule_digest", &self.policy_rule_digest)?;
        super::digest::validate_blake3_hex("revocation_epoch_digest", &self.revocation_epoch_digest)?;
        Ok(())
    }
}

/// Content-addressed BLAKE3 digest of a vat's policy-relevant capability surface.
///
/// The `surface_digest` intentionally commits only to `vat_id` and the sorted set
/// of [`VatCapabilitySliceEntry`] items — NOT to the global `policy_tree_hash` —
/// so a policy update touching other vats leaves this vat's `surface_digest`
/// invariant and enables BLAKE3 early cutoff.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VatCapabilitySurfaceDigest {
    pub vat_id: String,
    pub policy_tree_hash: String,
    pub surface_digest: String,
    pub capability_count: usize,
}

impl VatCapabilitySurfaceDigest {
    /// Compute a canonical, order-independent [`VatCapabilitySurfaceDigest`] for `vat_id`.
    pub fn compute(
        vat_id: impl Into<String>,
        policy_tree_hash: impl Into<String>,
        entries: &[VatCapabilitySliceEntry],
    ) -> Result<Self, super::error::PolicyRebaseError> {
        let vat_id = vat_id.into();
        let policy_tree_hash = policy_tree_hash.into();
        super::digest::validate_vat_id(&vat_id)?;
        super::digest::validate_blake3_hex("policy_tree_hash", &policy_tree_hash)?;
        if entries.len() > super::MAX_VAT_CAPABILITIES {
            return Err(super::error::PolicyRebaseError::CapabilityLimitExceeded {
                count: entries.len(),
                max: super::MAX_VAT_CAPABILITIES,
            });
        }

        let mut canonical_entries = std::collections::BTreeSet::new();
        for entry in entries {
            entry.validate()?;
            canonical_entries.insert(entry);
        }

        let surface_digest = super::digest::compute_surface_digest(&vat_id, &canonical_entries)?;
        Ok(Self {
            vat_id,
            policy_tree_hash,
            surface_digest,
            capability_count: canonical_entries.len(),
        })
    }

    /// Validate structural invariants of this digest record.
    pub fn validate(&self) -> Result<(), super::error::PolicyRebaseError> {
        super::digest::validate_vat_id(&self.vat_id)?;
        super::digest::validate_blake3_hex("policy_tree_hash", &self.policy_tree_hash)?;
        super::digest::validate_blake3_hex("surface_digest", &self.surface_digest)?;
        if self.capability_count > super::MAX_VAT_CAPABILITIES {
            return Err(super::error::PolicyRebaseError::CapabilityLimitExceeded {
                count: self.capability_count,
                max: super::MAX_VAT_CAPABILITIES,
            });
        }
        Ok(())
    }

    /// Recompute `surface_digest` from `entries` and verify exact equality.
    pub fn verify_against(&self, entries: &[VatCapabilitySliceEntry]) -> Result<(), super::error::PolicyRebaseError> {
        self.validate()?;
        let recomputed = Self::compute(&self.vat_id, &self.policy_tree_hash, entries)?;
        if self.surface_digest != recomputed.surface_digest || self.capability_count != recomputed.capability_count {
            return Err(super::error::PolicyRebaseError::SurfaceDigestMismatch {
                vat_id: self.vat_id.clone(),
                expected: self.surface_digest.clone(),
                actual: recomputed.surface_digest,
            });
        }
        Ok(())
    }
}

/// Verified baseline state for a vat under `policy_v1`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VatBaselineState {
    pub vat_id: String,
    pub surface: VatCapabilitySurfaceDigest,
    pub final_state_hash: String,
}

impl VatBaselineState {
    /// Construct and validate a verified vat baseline state.
    pub fn new(
        surface: VatCapabilitySurfaceDigest,
        final_state_hash: impl Into<String>,
    ) -> Result<Self, super::error::PolicyRebaseError> {
        surface.validate()?;
        let final_state_hash = final_state_hash.into();
        super::digest::validate_blake3_hex("final_state_hash", &final_state_hash)?;
        Ok(Self {
            vat_id: surface.vat_id.clone(),
            surface,
            final_state_hash,
        })
    }

    /// Validate all fields and cross-bindings fail-closed.
    pub fn validate(&self) -> Result<(), super::error::PolicyRebaseError> {
        super::digest::validate_vat_id(&self.vat_id)?;
        self.surface.validate()?;
        if self.vat_id != self.surface.vat_id {
            return Err(super::error::PolicyRebaseError::BaselineVatMismatch {
                baseline_vat: self.vat_id.clone(),
                surface_vat: self.surface.vat_id.clone(),
            });
        }
        super::digest::validate_blake3_hex("final_state_hash", &self.final_state_hash)?;
        Ok(())
    }
}

/// Reason a vat must replay its recorded effect log during policy rebase.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum VatReplayReason {
    /// The vat's capability-surface digest changed between `policy_v1` and `policy_v2`.
    CapabilitySurfaceChanged,
    /// No verified baseline existed for this vat under `policy_v1`.
    NewVatWithoutBaseline,
}

impl VatReplayReason {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CapabilitySurfaceChanged => "capability_surface_changed",
            Self::NewVatWithoutBaseline => "new_vat_without_baseline",
        }
    }
}

/// Per-vat rebase scheduling decision.
#[derive(Clone, Debug, Eq, PartialEq)]
#[octet::sealed_enum]
pub enum VatRebaseDecision {
    /// Vat's capability surface is invariant across `policy_v1 -> policy_v2`; reuse prior state.
    SkipEarlyCutoff {
        vat_id: String,
        surface_digest: String,
        reused_final_state_hash: String,
    },
    /// Vat's capability surface changed (or lacked baseline); replay its recorded effect log.
    ReplayRequired {
        vat_id: String,
        old_surface_digest: Option<String>,
        new_surface_digest: String,
        reason: VatReplayReason,
    },
}

impl VatRebaseDecision {
    #[must_use]
    pub fn vat_id(&self) -> &str {
        match self {
            Self::SkipEarlyCutoff { vat_id, .. } | Self::ReplayRequired { vat_id, .. } => vat_id,
        }
    }

    #[must_use]
    pub const fn is_early_cutoff(&self) -> bool {
        matches!(self, Self::SkipEarlyCutoff { .. })
    }
}
