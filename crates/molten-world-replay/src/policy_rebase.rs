//! Per-vat capability-surface digests and BLAKE3 early-cutoff planning for
//! policy-rebaseable distributed Molten world histories.
//!
//! When a global policy update swaps `policy_v1 -> policy_v2`, each vat's
//! policy-relevant capability slice is canonically hashed into a
//! [`VatCapabilitySurfaceDigest`]. Vats whose capability surface digest is
//! unchanged across the policy update hit [`VatRebaseDecision::SkipEarlyCutoff`]
//! and reuse their verified prior `final_state_hash` without replaying their
//! effect log; vats whose capability surface changed (or that lack a verified
//! baseline) are scheduled for [`VatRebaseDecision::ReplayRequired`].

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fmt;

/// Domain-separation tag for per-vat capability-surface digests.
pub const VAT_CAPABILITY_SURFACE_DOMAIN_V1: &str = "aspen.vat-capability-surface.v1";

/// Domain-separation tag for deterministic policy-rebase plans.
pub const POLICY_REBASE_PLAN_DOMAIN_V1: &str = "aspen.policy-rebase-plan.v1";

/// Expected lowercase hex length of a BLAKE3-256 digest.
pub const BLAKE3_HEX_LEN: usize = 64;

/// Maximum number of vats admitted in a single policy-rebase plan.
pub const MAX_REBASE_VATS: usize = 4096;

/// Maximum number of capability slice entries admitted for a single vat.
pub const MAX_VAT_CAPABILITIES: usize = 1024;

/// Maximum byte length of a vat identifier or capability string field.
pub const MAX_POLICY_REBASE_TEXT_BYTES: usize = 512;

/// Fail-closed validation and planning errors for policy-rebase early cutoff.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PolicyRebaseError {
    InvalidDigest { field: &'static str, value: String },
    InvalidVatId { vat_id: String },
    InvalidCapabilityEntry { field: &'static str },
    DuplicateVatId { vat_id: String },
    VatPolicyHashMismatch { vat_id: String, expected: String, actual: String },
    BaselineVatMismatch { baseline_vat: String, surface_vat: String },
    VatLimitExceeded { count: usize, max: usize },
    CapabilityLimitExceeded { count: usize, max: usize },
    SurfaceDigestMismatch { vat_id: String, expected: String, actual: String },
    PlanDigestMismatch { expected: String, actual: String },
    PlanCountMismatch,
    UnsortedDecisions,
}

impl fmt::Display for PolicyRebaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDigest { field, value } => {
                write!(
                    f,
                    "{field} must be a canonical 64-char lowercase BLAKE3 hex digest, got '{value}'"
                )
            }
            Self::InvalidVatId { vat_id } => {
                write!(f, "invalid vat_id '{vat_id}': must be bounded non-empty trimmed ASCII")
            }
            Self::InvalidCapabilityEntry { field } => {
                write!(f, "invalid capability slice field '{field}': must be bounded non-empty ASCII")
            }
            Self::DuplicateVatId { vat_id } => {
                write!(f, "duplicate vat_id '{vat_id}' in policy rebase input")
            }
            Self::VatPolicyHashMismatch {
                vat_id,
                expected,
                actual,
            } => {
                write!(
                    f,
                    "vat '{vat_id}' surface policy_tree_hash {actual} does not match expected {expected}"
                )
            }
            Self::BaselineVatMismatch {
                baseline_vat,
                surface_vat,
            } => {
                write!(
                    f,
                    "baseline vat_id '{baseline_vat}' does not match embedded surface vat_id '{surface_vat}'"
                )
            }
            Self::VatLimitExceeded { count, max } => {
                write!(f, "vat count {count} exceeds maximum {max}")
            }
            Self::CapabilityLimitExceeded { count, max } => {
                write!(f, "vat capability entry count {count} exceeds maximum {max}")
            }
            Self::SurfaceDigestMismatch {
                vat_id,
                expected,
                actual,
            } => {
                write!(
                    f,
                    "vat '{vat_id}' surface_digest mismatch: expected {expected}, computed {actual}"
                )
            }
            Self::PlanDigestMismatch { expected, actual } => {
                write!(f, "policy rebase plan_digest mismatch: expected {expected}, computed {actual}")
            }
            Self::PlanCountMismatch => {
                write!(f, "policy rebase plan early-cutoff / replay counts do not match decisions")
            }
            Self::UnsortedDecisions => {
                write!(f, "policy rebase plan decisions must be strictly sorted by vat_id")
            }
        }
    }
}

impl std::error::Error for PolicyRebaseError {}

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
    ) -> Result<Self, PolicyRebaseError> {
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
    pub fn validate(&self) -> Result<(), PolicyRebaseError> {
        if !is_bounded_ascii_text(&self.capability_action) {
            return Err(PolicyRebaseError::InvalidCapabilityEntry {
                field: "capability_action",
            });
        }
        if !is_bounded_ascii_text(&self.resource_scope) {
            return Err(PolicyRebaseError::InvalidCapabilityEntry {
                field: "resource_scope",
            });
        }
        validate_blake3_hex("policy_rule_digest", &self.policy_rule_digest)?;
        validate_blake3_hex("revocation_epoch_digest", &self.revocation_epoch_digest)?;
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
    ) -> Result<Self, PolicyRebaseError> {
        let vat_id = vat_id.into();
        let policy_tree_hash = policy_tree_hash.into();
        validate_vat_id(&vat_id)?;
        validate_blake3_hex("policy_tree_hash", &policy_tree_hash)?;
        if entries.len() > MAX_VAT_CAPABILITIES {
            return Err(PolicyRebaseError::CapabilityLimitExceeded {
                count: entries.len(),
                max: MAX_VAT_CAPABILITIES,
            });
        }

        let mut canonical_entries = BTreeSet::new();
        for entry in entries {
            entry.validate()?;
            canonical_entries.insert(entry);
        }

        let surface_digest = compute_surface_digest(&vat_id, &canonical_entries);
        Ok(Self {
            vat_id,
            policy_tree_hash,
            surface_digest,
            capability_count: canonical_entries.len(),
        })
    }

    /// Validate structural invariants of this digest record.
    pub fn validate(&self) -> Result<(), PolicyRebaseError> {
        validate_vat_id(&self.vat_id)?;
        validate_blake3_hex("policy_tree_hash", &self.policy_tree_hash)?;
        validate_blake3_hex("surface_digest", &self.surface_digest)?;
        if self.capability_count > MAX_VAT_CAPABILITIES {
            return Err(PolicyRebaseError::CapabilityLimitExceeded {
                count: self.capability_count,
                max: MAX_VAT_CAPABILITIES,
            });
        }
        Ok(())
    }

    /// Recompute `surface_digest` from `entries` and verify exact equality.
    pub fn verify_against(
        &self,
        entries: &[VatCapabilitySliceEntry],
    ) -> Result<(), PolicyRebaseError> {
        self.validate()?;
        let recomputed = Self::compute(&self.vat_id, &self.policy_tree_hash, entries)?;
        if self.surface_digest != recomputed.surface_digest
            || self.capability_count != recomputed.capability_count
        {
            return Err(PolicyRebaseError::SurfaceDigestMismatch {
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
    ) -> Result<Self, PolicyRebaseError> {
        surface.validate()?;
        let final_state_hash = final_state_hash.into();
        validate_blake3_hex("final_state_hash", &final_state_hash)?;
        Ok(Self {
            vat_id: surface.vat_id.clone(),
            surface,
            final_state_hash,
        })
    }

    /// Validate all fields and cross-bindings fail-closed.
    pub fn validate(&self) -> Result<(), PolicyRebaseError> {
        validate_vat_id(&self.vat_id)?;
        self.surface.validate()?;
        if self.vat_id != self.surface.vat_id {
            return Err(PolicyRebaseError::BaselineVatMismatch {
                baseline_vat: self.vat_id.clone(),
                surface_vat: self.surface.vat_id.clone(),
            });
        }
        validate_blake3_hex("final_state_hash", &self.final_state_hash)?;
        Ok(())
    }
}

/// Reason a vat must replay its recorded effect log during policy rebase.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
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

/// Deterministic per-vat policy-rebase plan with content-addressed `plan_digest`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PolicyRebasePlan {
    pub old_policy_tree_hash: String,
    pub new_policy_tree_hash: String,
    pub decisions: Vec<VatRebaseDecision>,
    pub early_cutoff_count: usize,
    pub replay_required_count: usize,
    pub plan_digest: String,
}

impl PolicyRebasePlan {
    /// Plan per-vat early cutoff vs selective replay across `old_policy_tree_hash -> new_policy_tree_hash`.
    pub fn plan(
        old_policy_tree_hash: impl Into<String>,
        new_policy_tree_hash: impl Into<String>,
        baselines: &[VatBaselineState],
        target_surfaces: &[VatCapabilitySurfaceDigest],
    ) -> Result<Self, PolicyRebaseError> {
        let old_policy_tree_hash = old_policy_tree_hash.into();
        let new_policy_tree_hash = new_policy_tree_hash.into();
        validate_blake3_hex("old_policy_tree_hash", &old_policy_tree_hash)?;
        validate_blake3_hex("new_policy_tree_hash", &new_policy_tree_hash)?;

        if baselines.len() > MAX_REBASE_VATS {
            return Err(PolicyRebaseError::VatLimitExceeded {
                count: baselines.len(),
                max: MAX_REBASE_VATS,
            });
        }
        if target_surfaces.len() > MAX_REBASE_VATS {
            return Err(PolicyRebaseError::VatLimitExceeded {
                count: target_surfaces.len(),
                max: MAX_REBASE_VATS,
            });
        }

        let mut baseline_map: BTreeMap<&str, &VatBaselineState> = BTreeMap::new();
        for baseline in baselines {
            baseline.validate()?;
            if baseline.surface.policy_tree_hash != old_policy_tree_hash {
                return Err(PolicyRebaseError::VatPolicyHashMismatch {
                    vat_id: baseline.vat_id.clone(),
                    expected: old_policy_tree_hash,
                    actual: baseline.surface.policy_tree_hash.clone(),
                });
            }
            if baseline_map.insert(baseline.vat_id.as_str(), baseline).is_some() {
                return Err(PolicyRebaseError::DuplicateVatId {
                    vat_id: baseline.vat_id.clone(),
                });
            }
        }

        let mut target_map: BTreeMap<&str, &VatCapabilitySurfaceDigest> = BTreeMap::new();
        for surface in target_surfaces {
            surface.validate()?;
            if surface.policy_tree_hash != new_policy_tree_hash {
                return Err(PolicyRebaseError::VatPolicyHashMismatch {
                    vat_id: surface.vat_id.clone(),
                    expected: new_policy_tree_hash,
                    actual: surface.policy_tree_hash.clone(),
                });
            }
            if target_map.insert(surface.vat_id.as_str(), surface).is_some() {
                return Err(PolicyRebaseError::DuplicateVatId {
                    vat_id: surface.vat_id.clone(),
                });
            }
        }

        let mut decisions = Vec::with_capacity(target_map.len());
        let mut early_cutoff_count = 0usize;
        let mut replay_required_count = 0usize;

        for (vat_id, target) in target_map {
            match baseline_map.get(vat_id) {
                Some(baseline) if baseline.surface.surface_digest == target.surface_digest => {
                    early_cutoff_count += 1;
                    decisions.push(VatRebaseDecision::SkipEarlyCutoff {
                        vat_id: target.vat_id.clone(),
                        surface_digest: target.surface_digest.clone(),
                        reused_final_state_hash: baseline.final_state_hash.clone(),
                    });
                }
                Some(baseline) => {
                    replay_required_count += 1;
                    decisions.push(VatRebaseDecision::ReplayRequired {
                        vat_id: target.vat_id.clone(),
                        old_surface_digest: Some(baseline.surface.surface_digest.clone()),
                        new_surface_digest: target.surface_digest.clone(),
                        reason: VatReplayReason::CapabilitySurfaceChanged,
                    });
                }
                None => {
                    replay_required_count += 1;
                    decisions.push(VatRebaseDecision::ReplayRequired {
                        vat_id: target.vat_id.clone(),
                        old_surface_digest: None,
                        new_surface_digest: target.surface_digest.clone(),
                        reason: VatReplayReason::NewVatWithoutBaseline,
                    });
                }
            }
        }

        let plan_digest = compute_plan_digest(
            &old_policy_tree_hash,
            &new_policy_tree_hash,
            &decisions,
            early_cutoff_count,
            replay_required_count,
        );

        Ok(Self {
            old_policy_tree_hash,
            new_policy_tree_hash,
            decisions,
            early_cutoff_count,
            replay_required_count,
            plan_digest,
        })
    }

    /// Look up the rebase decision for a specific vat.
    #[must_use]
    pub fn decision_for_vat(&self, vat_id: &str) -> Option<&VatRebaseDecision> {
        self.decisions
            .iter()
            .find(|decision| decision.vat_id() == vat_id)
    }

    /// Return the sorted vat IDs that require effect-log replay.
    #[must_use]
    pub fn vats_requiring_replay(&self) -> Vec<&str> {
        self.decisions
            .iter()
            .filter(|decision| !decision.is_early_cutoff())
            .map(VatRebaseDecision::vat_id)
            .collect()
    }

    /// Return the sorted vat IDs that hit BLAKE3 early cutoff.
    #[must_use]
    pub fn vats_hitting_early_cutoff(&self) -> Vec<&str> {
        self.decisions
            .iter()
            .filter(|decision| decision.is_early_cutoff())
            .map(VatRebaseDecision::vat_id)
            .collect()
    }

    /// Fail-closed verification of all digests, counts, ordering, and `plan_digest`.
    pub fn verify(&self) -> Result<(), PolicyRebaseError> {
        validate_blake3_hex("old_policy_tree_hash", &self.old_policy_tree_hash)?;
        validate_blake3_hex("new_policy_tree_hash", &self.new_policy_tree_hash)?;
        validate_blake3_hex("plan_digest", &self.plan_digest)?;

        let mut previous_vat: Option<&str> = None;
        let mut cutoff_count = 0usize;
        let mut replay_count = 0usize;
        for decision in &self.decisions {
            let vat_id = decision.vat_id();
            validate_vat_id(vat_id)?;
            if previous_vat.is_some_and(|prev| prev >= vat_id) {
                return Err(PolicyRebaseError::UnsortedDecisions);
            }
            previous_vat = Some(vat_id);

            match decision {
                VatRebaseDecision::SkipEarlyCutoff {
                    surface_digest,
                    reused_final_state_hash,
                    ..
                } => {
                    validate_blake3_hex("surface_digest", surface_digest)?;
                    validate_blake3_hex("reused_final_state_hash", reused_final_state_hash)?;
                    cutoff_count += 1;
                }
                VatRebaseDecision::ReplayRequired {
                    old_surface_digest,
                    new_surface_digest,
                    ..
                } => {
                    if let Some(old_digest) = old_surface_digest {
                        validate_blake3_hex("old_surface_digest", old_digest)?;
                    }
                    validate_blake3_hex("new_surface_digest", new_surface_digest)?;
                    replay_count += 1;
                }
            }
        }

        if cutoff_count != self.early_cutoff_count || replay_count != self.replay_required_count {
            return Err(PolicyRebaseError::PlanCountMismatch);
        }

        let recomputed = compute_plan_digest(
            &self.old_policy_tree_hash,
            &self.new_policy_tree_hash,
            &self.decisions,
            self.early_cutoff_count,
            self.replay_required_count,
        );
        if self.plan_digest != recomputed {
            return Err(PolicyRebaseError::PlanDigestMismatch {
                expected: self.plan_digest.clone(),
                actual: recomputed,
            });
        }

        Ok(())
    }
}

/// Returns `true` iff `value` is an exact 64-character lowercase hexadecimal BLAKE3 digest.
#[must_use]
pub fn is_canonical_blake3_hex(value: &str) -> bool {
    value.len() == BLAKE3_HEX_LEN
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn validate_blake3_hex(field: &'static str, value: &str) -> Result<(), PolicyRebaseError> {
    if is_canonical_blake3_hex(value) {
        Ok(())
    } else {
        Err(PolicyRebaseError::InvalidDigest {
            field,
            value: value.to_string(),
        })
    }
}

fn is_bounded_ascii_text(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_POLICY_REBASE_TEXT_BYTES
        && value.is_ascii()
        && value.trim() == value
        && !value.bytes().any(|byte| byte.is_ascii_control())
}

fn validate_vat_id(vat_id: &str) -> Result<(), PolicyRebaseError> {
    if is_bounded_ascii_text(vat_id) {
        Ok(())
    } else {
        Err(PolicyRebaseError::InvalidVatId {
            vat_id: vat_id.to_string(),
        })
    }
}

fn update_part(hasher: &mut blake3::Hasher, value: &[u8]) {
    let length = u64::try_from(value.len()).unwrap_or(u64::MAX);
    hasher.update(&length.to_le_bytes());
    hasher.update(value);
}

fn update_field(hasher: &mut blake3::Hasher, label: &str, value: &[u8]) {
    update_part(hasher, label.as_bytes());
    update_part(hasher, value);
}

fn compute_surface_digest(
    vat_id: &str,
    entries: &BTreeSet<&VatCapabilitySliceEntry>,
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(VAT_CAPABILITY_SURFACE_DOMAIN_V1.as_bytes());
    update_field(&mut hasher, "vat_id", vat_id.as_bytes());
    let count = u64::try_from(entries.len()).unwrap_or(u64::MAX);
    update_field(&mut hasher, "entry_count", &count.to_le_bytes());
    for entry in entries {
        update_field(&mut hasher, "capability_action", entry.capability_action.as_bytes());
        update_field(&mut hasher, "resource_scope", entry.resource_scope.as_bytes());
        update_field(&mut hasher, "policy_rule_digest", entry.policy_rule_digest.as_bytes());
        update_field(
            &mut hasher,
            "revocation_epoch_digest",
            entry.revocation_epoch_digest.as_bytes(),
        );
    }
    hasher.finalize().to_hex().to_string()
}

fn compute_plan_digest(
    old_policy_tree_hash: &str,
    new_policy_tree_hash: &str,
    decisions: &[VatRebaseDecision],
    early_cutoff_count: usize,
    replay_required_count: usize,
) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(POLICY_REBASE_PLAN_DOMAIN_V1.as_bytes());
    update_field(&mut hasher, "old_policy_tree_hash", old_policy_tree_hash.as_bytes());
    update_field(&mut hasher, "new_policy_tree_hash", new_policy_tree_hash.as_bytes());
    update_field(
        &mut hasher,
        "early_cutoff_count",
        &u64::try_from(early_cutoff_count).unwrap_or(u64::MAX).to_le_bytes(),
    );
    update_field(
        &mut hasher,
        "replay_required_count",
        &u64::try_from(replay_required_count).unwrap_or(u64::MAX).to_le_bytes(),
    );
    update_field(
        &mut hasher,
        "decision_count",
        &u64::try_from(decisions.len()).unwrap_or(u64::MAX).to_le_bytes(),
    );
    for decision in decisions {
        match decision {
            VatRebaseDecision::SkipEarlyCutoff {
                vat_id,
                surface_digest,
                reused_final_state_hash,
            } => {
                update_field(&mut hasher, "kind", b"skip_early_cutoff");
                update_field(&mut hasher, "vat_id", vat_id.as_bytes());
                update_field(&mut hasher, "surface_digest", surface_digest.as_bytes());
                update_field(
                    &mut hasher,
                    "reused_final_state_hash",
                    reused_final_state_hash.as_bytes(),
                );
            }
            VatRebaseDecision::ReplayRequired {
                vat_id,
                old_surface_digest,
                new_surface_digest,
                reason,
            } => {
                update_field(&mut hasher, "kind", b"replay_required");
                update_field(&mut hasher, "vat_id", vat_id.as_bytes());
                match old_surface_digest {
                    Some(old) => {
                        update_field(&mut hasher, "has_old_surface", &[1]);
                        update_field(&mut hasher, "old_surface_digest", old.as_bytes());
                    }
                    None => {
                        update_field(&mut hasher, "has_old_surface", &[0]);
                    }
                }
                update_field(&mut hasher, "new_surface_digest", new_surface_digest.as_bytes());
                update_field(&mut hasher, "reason", reason.as_str().as_bytes());
            }
        }
    }
    hasher.finalize().to_hex().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash_of(label: &str) -> String {
        blake3::hash(label.as_bytes()).to_hex().to_string()
    }

    fn slice_entry(action: &str, scope: &str, rule: &str, rev: &str) -> VatCapabilitySliceEntry {
        VatCapabilitySliceEntry::new(action, scope, hash_of(rule), hash_of(rev))
            .expect("valid slice entry")
    }

    // r[verify derive.aspen.early_cutoff]
    #[test]
    fn capability_surface_digest_is_order_independent_and_policy_hash_decoupled() {
        let e1 = slice_entry("document/read", "did:key:z6Mk/docs/", "rule-read-v1", "rev-0");
        let e2 = slice_entry("document/write", "did:key:z6Mk/docs/", "rule-write-v1", "rev-0");

        let surface_v1 = VatCapabilitySurfaceDigest::compute(
            "vat-alpha",
            hash_of("policy-v1"),
            &[e1.clone(), e2.clone()],
        )
        .expect("surface v1");

        // Reordered + duplicated entry under a different global policy_tree_hash:
        // surface_digest MUST remain identical so early cutoff triggers!
        let surface_v2 = VatCapabilitySurfaceDigest::compute(
            "vat-alpha",
            hash_of("policy-v2"),
            &[e2.clone(), e1.clone(), e2],
        )
        .expect("surface v2");

        assert_eq!(surface_v1.surface_digest, surface_v2.surface_digest);
        assert_eq!(surface_v1.capability_count, 2);
        assert_eq!(surface_v2.capability_count, 2);
        assert!(surface_v1.verify_against(&[e1, slice_entry("document/write", "did:key:z6Mk/docs/", "rule-write-v1", "rev-0")]).is_ok());
    }

    // r[verify derive.aspen.early_cutoff]
    #[test]
    fn policy_rebase_hits_early_cutoff_for_invariant_vats_and_selectively_replays_changed_vat() {
        let policy_v1 = hash_of("policy-tree-v1");
        let policy_v2 = hash_of("policy-tree-v2");

        let alpha_entries = vec![slice_entry("ledger/read", "vat://alpha/state", "rule-alpha", "rev-0")];
        let beta_entries_v1 = vec![slice_entry("ledger/write", "vat://beta/state", "rule-beta-v1", "rev-0")];
        let beta_entries_v2 = vec![slice_entry("ledger/write", "vat://beta/state", "rule-beta-v2-tightened", "rev-1")];
        let gamma_entries = vec![slice_entry("metrics/emit", "vat://gamma/obs", "rule-gamma", "rev-0")];

        let baselines = vec![
            VatBaselineState::new(
                VatCapabilitySurfaceDigest::compute("vat-alpha", &policy_v1, &alpha_entries).expect("alpha v1"),
                hash_of("alpha-final-v1"),
            )
            .expect("baseline alpha"),
            VatBaselineState::new(
                VatCapabilitySurfaceDigest::compute("vat-beta", &policy_v1, &beta_entries_v1).expect("beta v1"),
                hash_of("beta-final-v1"),
            )
            .expect("baseline beta"),
            VatBaselineState::new(
                VatCapabilitySurfaceDigest::compute("vat-gamma", &policy_v1, &gamma_entries).expect("gamma v1"),
                hash_of("gamma-final-v1"),
            )
            .expect("baseline gamma"),
        ];

        // Pass target surfaces in unsorted order to verify deterministic output ordering.
        let targets = vec![
            VatCapabilitySurfaceDigest::compute("vat-gamma", &policy_v2, &gamma_entries).expect("gamma v2"),
            VatCapabilitySurfaceDigest::compute("vat-beta", &policy_v2, &beta_entries_v2).expect("beta v2"),
            VatCapabilitySurfaceDigest::compute("vat-alpha", &policy_v2, &alpha_entries).expect("alpha v2"),
        ];

        let plan = PolicyRebasePlan::plan(&policy_v1, &policy_v2, &baselines, &targets)
            .expect("policy rebase plan");
        assert!(plan.verify().is_ok());
        assert_eq!(plan.early_cutoff_count, 2);
        assert_eq!(plan.replay_required_count, 1);
        assert_eq!(plan.vats_hitting_early_cutoff(), vec!["vat-alpha", "vat-gamma"]);
        assert_eq!(plan.vats_requiring_replay(), vec!["vat-beta"]);

        assert_eq!(
            plan.decision_for_vat("vat-alpha"),
            Some(&VatRebaseDecision::SkipEarlyCutoff {
                vat_id: "vat-alpha".to_string(),
                surface_digest: baselines[0].surface.surface_digest.clone(),
                reused_final_state_hash: hash_of("alpha-final-v1"),
            })
        );
        assert_eq!(
            plan.decision_for_vat("vat-beta"),
            Some(&VatRebaseDecision::ReplayRequired {
                vat_id: "vat-beta".to_string(),
                old_surface_digest: Some(baselines[1].surface.surface_digest.clone()),
                new_surface_digest: targets[1].surface_digest.clone(),
                reason: VatReplayReason::CapabilitySurfaceChanged,
            })
        );
    }

    // r[verify derive.aspen.early_cutoff]
    #[test]
    fn new_vat_without_baseline_requires_replay_and_tampering_fails_closed() {
        let policy_v1 = hash_of("policy-v1");
        let policy_v2 = hash_of("policy-v2");
        let delta_entries = vec![slice_entry("vat/spawn", "vat://delta", "rule-delta", "rev-0")];
        let target = VatCapabilitySurfaceDigest::compute("vat-delta", &policy_v2, &delta_entries)
            .expect("delta v2");

        let plan = PolicyRebasePlan::plan(&policy_v1, &policy_v2, &[], std::slice::from_ref(&target))
            .expect("plan with new vat");
        assert_eq!(plan.early_cutoff_count, 0);
        assert_eq!(plan.replay_required_count, 1);
        assert_eq!(
            plan.decision_for_vat("vat-delta"),
            Some(&VatRebaseDecision::ReplayRequired {
                vat_id: "vat-delta".to_string(),
                old_surface_digest: None,
                new_surface_digest: target.surface_digest,
                reason: VatReplayReason::NewVatWithoutBaseline,
            })
        );

        // Tamper with plan_digest -> fails closed.
        let mut tampered_plan = plan.clone();
        tampered_plan.plan_digest = hash_of("tampered");
        assert!(matches!(
            tampered_plan.verify(),
            Err(PolicyRebaseError::PlanDigestMismatch { .. })
        ));

        // Wrong policy_tree_hash on target surface -> fails closed.
        let mismatched_target =
            VatCapabilitySurfaceDigest::compute("vat-delta", hash_of("wrong-policy"), &delta_entries)
                .expect("mismatched target");
        assert!(matches!(
            PolicyRebasePlan::plan(&policy_v1, &policy_v2, &[], &[mismatched_target]),
            Err(PolicyRebaseError::VatPolicyHashMismatch { .. })
        ));

        // Duplicate vat_id -> fails closed.
        let dup_a = VatCapabilitySurfaceDigest::compute("vat-dup", &policy_v2, &delta_entries)
            .expect("dup a");
        let dup_b = VatCapabilitySurfaceDigest::compute("vat-dup", &policy_v2, &delta_entries)
            .expect("dup b");
        assert!(matches!(
            PolicyRebasePlan::plan(&policy_v1, &policy_v2, &[], &[dup_a, dup_b]),
            Err(PolicyRebaseError::DuplicateVatId { .. })
        ));
    }
}
