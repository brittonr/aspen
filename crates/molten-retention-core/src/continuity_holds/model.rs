//! Value types, strict `blake3:` Mantle CAS reference checks, and canonical `#![no_std]`
//! Preserves receipt builders for Continuity snapshot retention holds.

use molten_preserves_core::build;
use molten_preserves_core::identity::ContentRef;
use molten_preserves_core::model::PackedValue;

use super::authority::RetentionAuthorityAction;
use super::authority::VerifiedRetentionAuthorityWitness;
use crate::failure::KernelError;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::vocab::MAX_REFS;
use crate::vocab::validate_class;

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
    pub blob_ref: ContentRef,
    pub bao_outboard_ref: Option<ContentRef>,
    pub byte_len: u64,
}

impl MantleCasBlobRef {
    /// Parses a canonical Mantle CAS blob reference, rejecting ambient host paths, non-`blake3:`
    /// algorithms, and uppercase hex digests.
    pub fn parse(blob_ref: &str, bao_outboard_ref: Option<&str>, byte_len: u64) -> crate::failure::Result<Self> {
        let parsed_blob = ContentRef::parse(blob_ref)
            .map_err(|err| KernelError::invalid_harness(format!("invalid Mantle CAS blob ref `{blob_ref}`: {err}")))?;
        let parsed_bao = match bao_outboard_ref {
            Some(bao) => Some(ContentRef::parse(bao).map_err(|err| {
                KernelError::invalid_harness(format!("invalid Mantle CAS Bao outboard ref `{bao}`: {err}"))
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
    pub commit_ref: ContentRef,
    pub prolly_root_ref: ContentRef,
    pub prolly_subtree_refs: Vec<ContentRef>,
    pub mantle_blob_refs: Vec<MantleCasBlobRef>,
    pub retention_class: String,
    pub owner_ref: ContentRef,
    pub policy_refs: Vec<ContentRef>,
    pub evidence_refs: Vec<ContentRef>,
    pub expires_at_tick: u64,
    pub authority_witness: VerifiedRetentionAuthorityWitness,
}

/// Active named retention hold recorded in [`super::ContinuityRetentionLedger`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuitySnapshotHold {
    pub hold_name: String,
    pub hold_ref: ContentRef,
    pub commit_ref: ContentRef,
    pub prolly_root_ref: ContentRef,
    pub prolly_subtree_refs: Vec<ContentRef>,
    pub mantle_blob_refs: Vec<MantleCasBlobRef>,
    pub retention_class: String,
    pub owner_ref: ContentRef,
    pub policy_refs: Vec<ContentRef>,
    pub evidence_refs: Vec<ContentRef>,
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
    pub hold_ref: ContentRef,
    pub requester_ref: ContentRef,
    pub authority_evidence_refs: Vec<ContentRef>,
    pub authority_witness: Option<VerifiedRetentionAuthorityWitness>,
}

/// Canonical Mantle CAS GC-root manifest exported to host garbage collection (`onixos-gc.timer`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcRootManifest {
    pub manifest_ref: ContentRef,
    pub active_hold_refs: Vec<ContentRef>,
    pub protected_commit_refs: Vec<ContentRef>,
    pub protected_prolly_refs: Vec<ContentRef>,
    pub protected_mantle_blob_refs: Vec<ContentRef>,
    pub value: PackedValue,
}

/// Deterministic sweep eligibility split showing protected vs sweep-eligible digests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SweepProtectionReport {
    pub manifest_ref: ContentRef,
    pub protected_refs: Vec<ContentRef>,
    pub sweep_eligible_refs: Vec<ContentRef>,
}

/// Canonical Preserves receipt emitted when a Continuity snapshot hold is registered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcRootRegistrationReceipt {
    pub receipt_ref: ContentRef,
    pub hold_name: String,
    pub hold_ref: ContentRef,
    pub commit_ref: ContentRef,
    pub manifest_ref: ContentRef,
    pub expires_at_tick: u64,
    pub value: PackedValue,
}

/// Canonical Preserves receipt emitted on authority-gated hold release (or explicit TTL expiry).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GcRootReleaseReceipt {
    pub receipt_ref: ContentRef,
    pub decision: String,
    pub hold_name: String,
    pub hold_ref: ContentRef,
    pub release_reason: String,
    pub manifest_ref: ContentRef,
    pub value: PackedValue,
}

pub(super) fn validate_hold_request(
    request: &ContinuitySnapshotHoldRequest,
    now_tick: u64,
) -> crate::failure::Result<()> {
    validate_hold_name(&request.hold_name)?;
    validate_class(&request.retention_class)?;
    let witness = &request.authority_witness;
    if witness.action() != RetentionAuthorityAction::RegisterHold {
        return Err(KernelError::invalid_harness("continuity snapshot hold requires RegisterHold authority witness"));
    }
    if !witness.is_valid_at(now_tick) {
        return Err(KernelError::invalid_harness(
            "continuity snapshot hold authority witness is expired or not active",
        ));
    }
    if witness.target_hold_name() != request.hold_name || witness.actor_ref() != &request.owner_ref {
        return Err(KernelError::invalid_harness(
            "continuity snapshot hold authority witness does not match hold_name or owner_ref",
        ));
    }
    if request.policy_refs.is_empty() || request.evidence_refs.is_empty() {
        return Err(KernelError::invalid_harness("continuity snapshot hold requires policy and evidence refs"));
    }
    if request.mantle_blob_refs.is_empty() {
        return Err(KernelError::invalid_harness(
            "continuity snapshot hold must reference at least one Mantle CAS blob",
        ));
    }
    let total_refs = (request.prolly_subtree_refs.len() as u64)
        .saturating_add(request.mantle_blob_refs.len() as u64)
        .saturating_add(request.policy_refs.len() as u64)
        .saturating_add(request.evidence_refs.len() as u64);
    if total_refs > MAX_REFS {
        return Err(KernelError::invalid_harness("continuity snapshot hold reference count exceeds bound"));
    }
    if request.expires_at_tick <= now_tick {
        return Err(KernelError::invalid_harness("continuity snapshot hold expiry must exceed current logical tick"));
    }
    let ttl = request.expires_at_tick.saturating_sub(now_tick);
    if ttl > MAX_CONTINUITY_HOLD_TTL_TICKS {
        return Err(KernelError::invalid_harness("continuity snapshot hold TTL exceeds maximum bounded hold horizon"));
    }
    Ok(())
}

pub(super) fn canonical_hold_ref(request: &ContinuitySnapshotHoldRequest, now_tick: u64) -> ContentRef {
    let subtrees = sorted_ref_strings(&request.prolly_subtree_refs);
    let blobs = request
        .mantle_blob_refs
        .iter()
        .map(|b| {
            build::record("mantle-blob", vec![
                build::string(b.blob_ref.as_str()),
                optional_ref(b.bao_outboard_ref.as_ref()),
                build::u64_value(b.byte_len),
            ])
        })
        .collect();
    let hold_value = build::record("continuity-snapshot-hold-v1", vec![
        build::string(&request.hold_name),
        build::string(request.commit_ref.as_str()),
        build::string(request.prolly_root_ref.as_str()),
        build::sequence(subtrees),
        build::sequence(blobs),
        build::string(&request.retention_class),
        build::string(request.owner_ref.as_str()),
        build::u64_value(now_tick),
        build::u64_value(request.expires_at_tick),
    ]);
    ContentRef::of_value(&hold_value)
}

pub(super) fn build_manifest_value(
    hold_refs: &[ContentRef],
    commits: &[ContentRef],
    prolly: &[ContentRef],
    blobs: &[ContentRef],
) -> PackedValue {
    build::record("mantle-cas-gc-root-manifest-v1", vec![
        build::string(MANTLE_GC_ROOT_MANIFEST_SCHEMA),
        field("holds", build::sequence(ref_strings(hold_refs))),
        field("commits", build::sequence(ref_strings(commits))),
        field("prolly-nodes", build::sequence(ref_strings(prolly))),
        field("mantle-blobs", build::sequence(ref_strings(blobs))),
    ])
}

pub(super) fn build_registration_receipt(
    hold: &ContinuitySnapshotHold,
    manifest_ref: &ContentRef,
) -> GcRootRegistrationReceipt {
    let value = build::record("mantle-cas-gc-root-registration-v1", vec![
        build::string(MANTLE_GC_ROOT_REGISTRATION_SCHEMA),
        field("hold-name", build::string(&hold.hold_name)),
        field("hold-ref", build::string(hold.hold_ref.as_str())),
        field("commit-ref", build::string(hold.commit_ref.as_str())),
        field("prolly-root-ref", build::string(hold.prolly_root_ref.as_str())),
        field("manifest-ref", build::string(manifest_ref.as_str())),
        field("expires-at-tick", build::u64_value(hold.expires_at_tick)),
    ]);
    GcRootRegistrationReceipt {
        receipt_ref: ContentRef::of_value(&value),
        hold_name: hold.hold_name.clone(),
        hold_ref: hold.hold_ref.clone(),
        commit_ref: hold.commit_ref.clone(),
        manifest_ref: manifest_ref.clone(),
        expires_at_tick: hold.expires_at_tick,
        value,
    }
}

pub(super) fn build_release_receipt(
    decision: &str,
    hold_name: &str,
    hold_ref: &ContentRef,
    release_reason: &str,
    manifest_ref: &ContentRef,
) -> GcRootReleaseReceipt {
    let value = build::record("mantle-cas-gc-root-release-v1", vec![
        build::string(MANTLE_GC_ROOT_RELEASE_SCHEMA),
        field("decision", build::string(decision)),
        field("hold-name", build::string(hold_name)),
        field("hold-ref", build::string(hold_ref.as_str())),
        field("reason", build::string(release_reason)),
        field("manifest-ref", build::string(manifest_ref.as_str())),
    ]);
    GcRootReleaseReceipt {
        receipt_ref: ContentRef::of_value(&value),
        decision: decision.to_string(),
        hold_name: hold_name.to_string(),
        hold_ref: hold_ref.clone(),
        release_reason: release_reason.to_string(),
        manifest_ref: manifest_ref.clone(),
        value,
    }
}

pub(super) fn validate_hold_name(name: &str) -> crate::failure::Result<()> {
    if name.is_empty()
        || name.len() > 128
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
    {
        return Err(KernelError::invalid_harness(format!("invalid continuity retention hold name `{name}`")));
    }
    Ok(())
}

fn sorted_ref_strings(refs: &[ContentRef]) -> Vec<PackedValue> {
    let mut sorted = refs.to_vec();
    sorted.sort();
    sorted.dedup();
    ref_strings(&sorted)
}

fn ref_strings(refs: &[ContentRef]) -> Vec<PackedValue> {
    refs.iter().map(|r| build::string(r.as_str())).collect()
}

fn optional_ref(value: Option<&ContentRef>) -> PackedValue {
    match value {
        Some(r) => build::record("some", vec![build::string(r.as_str())]),
        None => build::record("none", Vec::new()),
    }
}

fn field(label: &'static str, value: PackedValue) -> PackedValue {
    build::record(label, vec![value])
}
