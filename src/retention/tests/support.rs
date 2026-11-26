//! Shared store paths, record builders and admission seeds for the retention shell tests.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

use crate::retention::*;

const STORE_DIR: &str = "retention";
const GC_PLAN_DIR: &str = "gc-plans";
const GC_APPLY_DIR: &str = "gc-applies";
const GC_EXECUTE_DIR: &str = "gc-executes";
const GC_AUDIT_DIR: &str = "gc-audits";
const RECEIPT_DIR: &str = "receipts";
const TOMBSTONE_DIR: &str = "tombstones";
pub(super) const PROFILE_FILE: &str = "bundle-profile.preserves";
pub(super) const REDACTED_DIR: &str = "redacted";
pub(super) const MATERIALIZATION_RECEIPT_FILE: &str = "materialization-receipt.preserves";

fn store_dir(root: &std::path::Path) -> std::path::PathBuf {
    root.join(STORE_DIR)
}

pub(super) fn gc_plans_dir(root: &std::path::Path) -> std::path::PathBuf {
    store_dir(root).join(GC_PLAN_DIR)
}

pub(super) fn gc_applies_dir(root: &std::path::Path) -> std::path::PathBuf {
    store_dir(root).join(GC_APPLY_DIR)
}

pub(super) fn gc_audits_dir(root: &std::path::Path) -> std::path::PathBuf {
    store_dir(root).join(GC_AUDIT_DIR)
}

pub(super) fn receipts_dir(root: &std::path::Path) -> std::path::PathBuf {
    store_dir(root).join(RECEIPT_DIR)
}

pub(super) fn tombstones_dir(root: &std::path::Path) -> std::path::PathBuf {
    store_dir(root).join(TOMBSTONE_DIR)
}

pub(super) fn ref_file_name(reference: &str) -> String {
    reference.replace(':', "_")
}

pub(super) fn gc_execute_path(root: &std::path::Path, reference: &str) -> std::path::PathBuf {
    store_dir(root).join(GC_EXECUTE_DIR).join(format!("{}.preserves", ref_file_name(reference)))
}

pub(super) fn tombstone_path(root: &std::path::Path, reference: &str) -> std::path::PathBuf {
    tombstones_dir(root).join(format!("{}.preserves", ref_file_name(reference)))
}

pub(super) fn write_store_value(path: &std::path::Path, value: &preserves::IOValue) -> crate::error::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(crate::error::Failure::from)?;
    }
    std::fs::write(path, crate::preserves_rail::to_text(value)?).map_err(crate::error::Failure::from)
}

pub(super) fn read_store_value(path: &std::path::Path) -> crate::error::Result<preserves::IOValue> {
    let text = std::fs::read_to_string(path).map_err(crate::error::Failure::from)?;
    crate::preserves_rail::parse_text(&text)
}

/// The `IOValue` of a facade artifact value, for handing it to `IOValue`-only rails.
pub(super) fn io_value_of(value: &molten_preserves_core::model::PackedValue) -> preserves::IOValue {
    crate::preserves_rail::iovalue_from_packed(value).expect("artifact iovalue")
}

pub(super) fn object_record(object_ref: &str, object_kind: &str) -> preserves::IOValue {
    crate::preserves_rail::record("object", vec![
        crate::preserves_rail::string(object_ref),
        crate::preserves_rail::string(object_kind),
    ])
}

pub(super) fn optional_ref_record(reference: Option<&str>) -> preserves::IOValue {
    reference.map_or_else(
        || crate::preserves_rail::record("none", Vec::new()),
        |value| crate::preserves_rail::record("some", vec![crate::preserves_rail::string(value)]),
    )
}

pub(super) fn text_sequence(values: &[String]) -> preserves::IOValue {
    crate::preserves_rail::sequence(values.iter().map(crate::preserves_rail::string).collect())
}

pub(super) fn checks_record(checks: &[(&str, &str)]) -> preserves::IOValue {
    crate::preserves_rail::record("checks", vec![crate::preserves_rail::sequence(
        checks
            .iter()
            .map(|(name, status)| {
                crate::preserves_rail::record("check", vec![
                    crate::preserves_rail::string(name),
                    crate::preserves_rail::string(status),
                ])
            })
            .collect(),
    )])
}

/// The shell's synthetic ref for a label (`retention-synthetic-ref`), used to forge pending
/// receipts.
pub(super) fn synthetic_label_ref(label: &str) -> String {
    crate::preserves_rail::canonical_hash(&crate::preserves_rail::record("retention-synthetic-ref", vec![
        crate::preserves_rail::string(label),
    ]))
    .expect("synthetic ref")
}

pub(super) fn fake_ref(label: &str) -> String {
    crate::preserves_rail::canonical_hash(&crate::preserves_rail::record("retention-test-ref", vec![
        crate::preserves_rail::string(label),
    ]))
    .expect("fake ref")
}

pub(super) fn store_file_count(dir: &std::path::Path) -> usize {
    if !dir.exists() {
        return 0;
    }
    std::fs::read_dir(dir).expect("read store dir").filter_map(std::result::Result::ok).count()
}

pub(super) fn temp_dir(name: &str) -> std::path::PathBuf {
    crate::test_support::cleanup_stale_molten_temp_dirs();
    static TEMP_DIR_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nonce = TEMP_DIR_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("molten-{name}-{}-{nonce}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("remove stale temp dir");
    }
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

pub(super) fn assert_summary_contains(value: &dyn ArtifactValue, expected: &str) {
    let summary = summary(value).expect("retention summary");
    assert!(summary.contains(expected), "{summary}");
}

pub(super) struct AdmissionFixtureInput<'a> {
    pub(super) root: &'a std::path::Path,
    pub(super) kind: &'a str,
    pub(super) label: &'a str,
    pub(super) requester_ref: &'a str,
    pub(super) object_ref: &'a str,
    pub(super) object_kind: &'a str,
    pub(super) retention_class: &'a str,
    pub(super) action: &'a str,
    pub(super) remote_refs: &'a [String],
    pub(super) is_reference_index_complete: bool,
    pub(super) is_current: bool,
    pub(super) revoked_refs: &'a [String],
}

pub(super) fn store_admission_fixture(input: AdmissionFixtureInput<'_>) -> String {
    store_evidence_admission(input.root, &EvidenceAdmissionInput {
        kind: input.kind,
        decision: "pass",
        requester_ref: input.requester_ref,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
        bound_refs: &[fake_ref(input.label)],
        retained_refs: &[],
        remote_refs: input.remote_refs,
        is_reference_index_complete: input.is_reference_index_complete,
        is_current: input.is_current,
        revoked_refs: input.revoked_refs,
        diagnostics: &[],
    })
    .expect("store test admission")
    .admission_ref
}

pub(super) struct ClearanceFixtureInput<'a> {
    pub(super) root: &'a std::path::Path,
    pub(super) label: &'a str,
    pub(super) requester_ref: &'a str,
    pub(super) peer_ref: &'a str,
    pub(super) object_ref: &'a str,
    pub(super) remote_ref: &'a str,
    pub(super) policy_ref: &'a str,
    pub(super) authority_ref: &'a str,
    pub(super) is_current: bool,
    pub(super) revoked_refs: &'a [String],
    pub(super) retained_refs: &'a [String],
}

/// A passing remote clearance for a `chunk` / durable-value / delete scope.
pub(super) fn store_clearance_fixture(input: ClearanceFixtureInput<'_>) -> String {
    store_remote_gc_clearance(input.root, &RemoteGcClearanceInput {
        decision: "pass",
        requester_ref: input.requester_ref,
        peer_ref: input.peer_ref,
        object_ref: input.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        remote_ref: input.remote_ref,
        policy_ref: input.policy_ref,
        authority_ref: input.authority_ref,
        evidence_refs: &[fake_ref(input.label)],
        retained_refs: input.retained_refs,
        is_current: input.is_current,
        revoked_refs: input.revoked_refs,
        diagnostics: &[],
    })
    .expect("store test remote clearance")
    .clearance_ref
}

pub(super) struct SeedInput<'a> {
    pub(super) root: &'a std::path::Path,
    pub(super) kind: &'a str,
    pub(super) label: String,
    pub(super) requester_ref: &'a str,
    pub(super) object_ref: &'a str,
    pub(super) remote_refs: &'a [String],
}

/// A current, complete admission for a `chunk` / durable-value / delete scope.
pub(super) fn seed_ref(input: SeedInput<'_>) -> String {
    store_admission_fixture(AdmissionFixtureInput {
        root: input.root,
        kind: input.kind,
        label: &input.label,
        requester_ref: input.requester_ref,
        object_ref: input.object_ref,
        object_kind: "chunk",
        retention_class: CLASS_DURABLE_VALUE,
        action: ACTION_DELETE,
        remote_refs: input.remote_refs,
        is_reference_index_complete: true,
        is_current: true,
        revoked_refs: &[],
    })
}

/// Policy, authority, support, reference-index and remote-GC admissions labelled `{label}-{kind}`.
pub(super) fn seed_set(
    root: &std::path::Path,
    label: &str,
    requester_ref: &str,
    object_ref: &str,
    remote_refs: &[String],
) -> [String; 5] {
    let empty_refs: &[String] = &[];
    [
        (ADMISSION_KIND_POLICY, "policy", empty_refs),
        (ADMISSION_KIND_AUTHORITY, "authority", empty_refs),
        (ADMISSION_KIND_SUPPORTING_EVIDENCE, "support", empty_refs),
        (ADMISSION_KIND_REFERENCE_INDEX, "index", empty_refs),
        (ADMISSION_KIND_REMOTE_GC, "remote-gc", remote_refs),
    ]
    .map(|(kind, suffix, remote_refs)| {
        seed_ref(SeedInput {
            root,
            kind,
            label: format!("{label}-{suffix}"),
            requester_ref,
            object_ref,
            remote_refs,
        })
    })
}
