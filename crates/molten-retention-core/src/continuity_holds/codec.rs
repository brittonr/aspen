//! Canonical `#![no_std]` Preserves digest and receipt builders for Continuity snapshot holds.

use alloc::string::ToString;

pub const MANTLE_GC_ROOT_MANIFEST_SCHEMA: &str = "molten.retention.mantle-cas-gc-root-manifest.v1";
pub const MANTLE_GC_ROOT_REGISTRATION_SCHEMA: &str = "molten.retention.mantle-cas-gc-root-registration.v1";
pub const MANTLE_GC_ROOT_RELEASE_SCHEMA: &str = "molten.retention.mantle-cas-gc-root-release.v1";

pub(super) fn canonical_hold_ref(
    request: &super::model::ContinuitySnapshotHoldRequest,
    now_tick: u64,
) -> molten_preserves_core::identity::ContentRef {
    let subtrees = sorted_ref_strings(&request.prolly_subtree_refs);
    let blobs = request
        .mantle_blob_refs
        .iter()
        .map(|b| {
            molten_preserves_core::build::record("mantle-blob", alloc::vec![
                molten_preserves_core::build::string(b.blob_ref.as_str()),
                optional_ref(b.bao_outboard_ref.as_ref()),
                molten_preserves_core::build::u64_value(b.byte_len),
            ])
        })
        .collect();
    let hold_value = molten_preserves_core::build::record("continuity-snapshot-hold-v1", alloc::vec![
        molten_preserves_core::build::string(&request.hold_name),
        molten_preserves_core::build::string(request.commit_ref.as_str()),
        molten_preserves_core::build::string(request.prolly_root_ref.as_str()),
        molten_preserves_core::build::sequence(subtrees),
        molten_preserves_core::build::sequence(blobs),
        molten_preserves_core::build::string(&request.retention_class),
        molten_preserves_core::build::string(request.owner_ref.as_str()),
        molten_preserves_core::build::u64_value(now_tick),
        molten_preserves_core::build::u64_value(request.expires_at_tick),
    ]);
    let hold_ref = molten_preserves_core::identity::ContentRef::of_value(&hold_value);
    debug_assert!(!request.hold_name.is_empty());
    debug_assert!(hold_ref.as_str().starts_with("blake3:"));
    hold_ref
}

pub(super) fn build_manifest_value(
    hold_refs: &[molten_preserves_core::identity::ContentRef],
    commits: &[molten_preserves_core::identity::ContentRef],
    prolly: &[molten_preserves_core::identity::ContentRef],
    blobs: &[molten_preserves_core::identity::ContentRef],
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("mantle-cas-gc-root-manifest-v1", alloc::vec![
        molten_preserves_core::build::string(MANTLE_GC_ROOT_MANIFEST_SCHEMA),
        field("holds", molten_preserves_core::build::sequence(ref_strings(hold_refs))),
        field("commits", molten_preserves_core::build::sequence(ref_strings(commits))),
        field("prolly-nodes", molten_preserves_core::build::sequence(ref_strings(prolly))),
        field("mantle-blobs", molten_preserves_core::build::sequence(ref_strings(blobs))),
    ])
}

pub(super) fn build_registration_receipt(
    hold: &super::model::ContinuitySnapshotHold,
    manifest_ref: &molten_preserves_core::identity::ContentRef,
) -> super::model::GcRootRegistrationReceipt {
    let value = molten_preserves_core::build::record("mantle-cas-gc-root-registration-v1", alloc::vec![
        molten_preserves_core::build::string(MANTLE_GC_ROOT_REGISTRATION_SCHEMA),
        field("hold-name", molten_preserves_core::build::string(&hold.hold_name)),
        field("hold-ref", molten_preserves_core::build::string(hold.hold_ref.as_str())),
        field("commit-ref", molten_preserves_core::build::string(hold.commit_ref.as_str())),
        field("prolly-root-ref", molten_preserves_core::build::string(hold.prolly_root_ref.as_str())),
        field("manifest-ref", molten_preserves_core::build::string(manifest_ref.as_str())),
        field("expires-at-tick", molten_preserves_core::build::u64_value(hold.expires_at_tick)),
    ]);
    let receipt_ref = molten_preserves_core::identity::ContentRef::of_value(&value);
    debug_assert!(!hold.hold_name.is_empty());
    debug_assert!(receipt_ref.as_str().starts_with("blake3:"));
    super::model::GcRootRegistrationReceipt {
        receipt_ref,
        hold_name: hold.hold_name.clone(),
        hold_ref: hold.hold_ref.clone(),
        commit_ref: hold.commit_ref.clone(),
        manifest_ref: manifest_ref.clone(),
        expires_at_tick: hold.expires_at_tick,
        value,
    }
}

pub(super) struct ReleaseReceiptInput<'a> {
    pub decision: &'a str,
    pub hold_name: &'a str,
    pub hold_ref: &'a molten_preserves_core::identity::ContentRef,
    pub release_reason: &'a str,
    pub manifest_ref: &'a molten_preserves_core::identity::ContentRef,
}

pub(super) fn build_release_receipt(input: ReleaseReceiptInput<'_>) -> super::model::GcRootReleaseReceipt {
    let value = molten_preserves_core::build::record("mantle-cas-gc-root-release-v1", alloc::vec![
        molten_preserves_core::build::string(MANTLE_GC_ROOT_RELEASE_SCHEMA),
        field("decision", molten_preserves_core::build::string(input.decision)),
        field("hold-name", molten_preserves_core::build::string(input.hold_name)),
        field("hold-ref", molten_preserves_core::build::string(input.hold_ref.as_str())),
        field("reason", molten_preserves_core::build::string(input.release_reason)),
        field("manifest-ref", molten_preserves_core::build::string(input.manifest_ref.as_str())),
    ]);
    super::model::GcRootReleaseReceipt {
        receipt_ref: molten_preserves_core::identity::ContentRef::of_value(&value),
        decision: input.decision.to_string(),
        hold_name: input.hold_name.to_string(),
        hold_ref: input.hold_ref.clone(),
        release_reason: input.release_reason.to_string(),
        manifest_ref: input.manifest_ref.clone(),
        value,
    }
}

fn sorted_ref_strings(
    refs: &[molten_preserves_core::identity::ContentRef],
) -> alloc::vec::Vec<molten_preserves_core::model::PackedValue> {
    let mut sorted = refs.to_vec();
    sorted.sort();
    sorted.dedup();
    ref_strings(&sorted)
}

fn ref_strings(
    refs: &[molten_preserves_core::identity::ContentRef],
) -> alloc::vec::Vec<molten_preserves_core::model::PackedValue> {
    refs.iter().map(|r| molten_preserves_core::build::string(r.as_str())).collect()
}

fn optional_ref(
    value: Option<&molten_preserves_core::identity::ContentRef>,
) -> molten_preserves_core::model::PackedValue {
    match value {
        Some(r) => {
            molten_preserves_core::build::record("some", alloc::vec![molten_preserves_core::build::string(r.as_str())])
        }
        None => molten_preserves_core::build::record("none", alloc::vec::Vec::new()),
    }
}

fn field(
    label: &'static str,
    value: molten_preserves_core::model::PackedValue,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(label, alloc::vec![value])
}
