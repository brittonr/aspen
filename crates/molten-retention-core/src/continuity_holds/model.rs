//! Value types, strict `blake3:` Mantle CAS reference checks, and canonical `#![no_std]`
//! Preserves receipt builders for Continuity snapshot retention holds.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub const MANTLE_GC_ROOT_MANIFEST_SCHEMA: &str = "molten.retention.mantle-cas-gc-root-manifest.v1";
pub const MANTLE_GC_ROOT_REGISTRATION_SCHEMA: &str = "molten.retention.mantle-cas-gc-root-registration.v1";
pub const MANTLE_GC_ROOT_RELEASE_SCHEMA: &str = "molten.retention.mantle-cas-gc-root-release.v1";

/// Maximum concurrent named Continuity snapshot holds admitted in one ledger.
pub const MAX_CONTINUITY_HOLDS: usize = 256;
/// Maximum explicit TTL horizon (in logical ticks) per Continuity retention hold so pins cannot
/// leak unboundedly after device loss.
pub const MAX_CONTINUITY_HOLD_TTL_TICKS: u64 = 604_800;

/// Typed Mantle CAS blob reference carrying canonical lowercase `blake3:` digest and optional Bao
/// verified-streaming outboard digest.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct MantleCasBlobRef {
    pub blob_ref: molten_preserves_core::identity::ContentRef,
    pub bao_outboard_ref: Option<molten_preserves_core::identity::ContentRef>,
    pub byte_len: u64,
}

impl MantleCasBlobRef {
    /// Parses a canonical Mantle CAS blob reference, rejecting ambient host paths, non-`blake3:`
    /// algorithms, and uppercase hex digests.
    pub fn parse(blob_ref: &str, bao_outboard_ref: Option<&str>, byte_len: u64) -> crate::failure::Result<Self> {
        let parsed_blob = molten_preserves_core::identity::ContentRef::parse(blob_ref).map_err(|err| {
            crate::failure::KernelError::invalid_harness(format!("invalid Mantle CAS blob ref `{blob_ref}`: {err}"))
        })?;
        let parsed_bao = match bao_outboard_ref {
            Some(bao) => Some(molten_preserves_core::identity::ContentRef::parse(bao).map_err(|err| {
                crate::failure::KernelError::invalid_harness(format!(
                    "invalid Mantle CAS Bao outboard ref `{bao}`: {err}"
                ))
            })?),
            None => None,
        };
        Ok(Self {
            blob_ref: parsed_blob,
            bao_outboard_ref: parsed_bao,
            byte_len,
        })
    }
}

/// Request to register a named retention hold protecting a Continuity or Workspace `WorldCommit`
/// closure (Prolly state root + subtrees + Mantle CAS blobs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuitySnapshotHoldRequest {
    pub hold_name: String,
    pub commit_ref: molten_preserves_core::identity::ContentRef,
    pub prolly_root_ref: molten_preserves_core::identity::ContentRef,
    pub prolly_subtree_refs: Vec<molten_preserves_core::identity::ContentRef>,
    pub mantle_blob_refs: Vec<MantleCasBlobRef>,
    pub retention_class: String,
    pub owner_ref: molten_preserves_core::identity::ContentRef,
    pub policy_refs: Vec<molten_preserves_core::identity::ContentRef>,
    pub evidence_refs: Vec<molten_preserves_core::identity::ContentRef>,
    pub expires_at_tick: u64,
    pub authority_witness: super::permit::VerifiedRetentionAuthorityWitness,
}

/// Active named retention hold recorded in [`super::ContinuityRetentionLedger`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuitySnapshotHold {
    pub hold_name: String,
    pub hold_ref: molten_preserves_core::identity::ContentRef,
    pub commit_ref: molten_preserves_core::identity::ContentRef,
    pub prolly_root_ref: molten_preserves_core::identity::ContentRef,
    pub prolly_subtree_refs: Vec<molten_preserves_core::identity::ContentRef>,
    pub mantle_blob_refs: Vec<MantleCasBlobRef>,
    pub retention_class: String,
    pub owner_ref: molten_preserves_core::identity::ContentRef,
    pub policy_refs: Vec<molten_preserves_core::identity::ContentRef>,
    pub evidence_refs: Vec<molten_preserves_core::identity::ContentRef>,
    pub registered_at_tick: u64,
    pub expires_at_tick: u64,
}

/// Authority-gated request to release an active named retention hold.
///
/// Requires a non-constructible [`VerifiedRetentionAuthorityWitness`] minted by
/// [`super::admit_retention_authority`] (never a caller-asserted boolean).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuityHoldReleaseRequest {
    pub hold_name: String,
    pub hold_ref: molten_preserves_core::identity::ContentRef,
    pub requester_ref: molten_preserves_core::identity::ContentRef,
    pub authority_evidence_refs: Vec<molten_preserves_core::identity::ContentRef>,
    pub authority_witness: Option<super::permit::VerifiedRetentionAuthorityWitness>,
}

/// Canonical Mantle CAS GC-root manifest exported to host garbage collection (`onixos-gc.timer`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcRootManifest {
    pub manifest_ref: molten_preserves_core::identity::ContentRef,
    pub active_hold_refs: Vec<molten_preserves_core::identity::ContentRef>,
    pub protected_commit_refs: Vec<molten_preserves_core::identity::ContentRef>,
    pub protected_prolly_refs: Vec<molten_preserves_core::identity::ContentRef>,
    pub protected_mantle_blob_refs: Vec<molten_preserves_core::identity::ContentRef>,
    pub value: molten_preserves_core::model::PackedValue,
}

/// Deterministic sweep eligibility split showing protected vs sweep-eligible digests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SweepProtectionReport {
    pub manifest_ref: molten_preserves_core::identity::ContentRef,
    pub protected_refs: Vec<molten_preserves_core::identity::ContentRef>,
    pub sweep_eligible_refs: Vec<molten_preserves_core::identity::ContentRef>,
}

/// Canonical Preserves receipt emitted when a Continuity snapshot hold is registered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcRootRegistrationReceipt {
    pub receipt_ref: molten_preserves_core::identity::ContentRef,
    pub hold_name: String,
    pub hold_ref: molten_preserves_core::identity::ContentRef,
    pub commit_ref: molten_preserves_core::identity::ContentRef,
    pub manifest_ref: molten_preserves_core::identity::ContentRef,
    pub expires_at_tick: u64,
    pub value: molten_preserves_core::model::PackedValue,
}

/// Canonical Preserves receipt emitted on authority-gated hold release (or explicit TTL expiry).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcRootReleaseReceipt {
    pub receipt_ref: molten_preserves_core::identity::ContentRef,
    pub decision: String,
    pub hold_name: String,
    pub hold_ref: molten_preserves_core::identity::ContentRef,
    pub release_reason: String,
    pub manifest_ref: molten_preserves_core::identity::ContentRef,
    pub value: molten_preserves_core::model::PackedValue,
}

pub(super) fn validate_hold_request(
    request: &ContinuitySnapshotHoldRequest,
    now_tick: u64,
) -> crate::failure::Result<()> {
    validate_hold_name(&request.hold_name)?;
    crate::vocab::validate_class(&request.retention_class)?;
    let witness = &request.authority_witness;
    if witness.action() != super::permit::RetentionAuthorityAction::RegisterHold {
        return Err(crate::failure::KernelError::invalid_harness(
            "continuity snapshot hold requires RegisterHold authority witness",
        ));
    }
    if !witness.is_valid_at(now_tick) {
        return Err(crate::failure::KernelError::invalid_harness(
            "continuity snapshot hold authority witness is expired or not active",
        ));
    }
    if witness.target_hold_name() != request.hold_name || witness.actor_ref() != &request.owner_ref {
        return Err(crate::failure::KernelError::invalid_harness(
            "continuity snapshot hold authority witness does not match hold_name or owner_ref",
        ));
    }
    if request.policy_refs.is_empty() || request.evidence_refs.is_empty() {
        return Err(crate::failure::KernelError::invalid_harness(
            "continuity snapshot hold requires policy and evidence refs",
        ));
    }
    if request.mantle_blob_refs.is_empty() {
        return Err(crate::failure::KernelError::invalid_harness(
            "continuity snapshot hold must reference at least one Mantle CAS blob",
        ));
    }
    let total_refs = (request.prolly_subtree_refs.len() as u64)
        .saturating_add(request.mantle_blob_refs.len() as u64)
        .saturating_add(request.policy_refs.len() as u64)
        .saturating_add(request.evidence_refs.len() as u64);
    if total_refs > crate::vocab::MAX_REFS {
        return Err(crate::failure::KernelError::invalid_harness(
            "continuity snapshot hold reference count exceeds bound",
        ));
    }
    if request.expires_at_tick <= now_tick {
        return Err(crate::failure::KernelError::invalid_harness(
            "continuity snapshot hold expiry must exceed current logical tick",
        ));
    }
    let ttl = request.expires_at_tick.saturating_sub(now_tick);
    if ttl > MAX_CONTINUITY_HOLD_TTL_TICKS {
        return Err(crate::failure::KernelError::invalid_harness(
            "continuity snapshot hold TTL exceeds maximum bounded hold horizon",
        ));
    }
    Ok(())
}

pub(super) fn validate_hold_name(name: &str) -> crate::failure::Result<()> {
    if name.is_empty()
        || name.len() > 128
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
    {
        return Err(crate::failure::KernelError::invalid_harness(format!(
            "invalid continuity retention hold name `{name}`"
        )));
    }
    Ok(())
}
