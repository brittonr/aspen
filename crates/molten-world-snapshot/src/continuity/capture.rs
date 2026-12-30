//! Fail-closed Continuity & Mesh Drop (`onix.mesh.drop.v1`) `WorldCommit` capture with Mantle
//! CAS (BLAKE3 + Bao) closure verification and mutable revision-fence drift detection.

use molten_core::world_commit::CapturePlan;
use molten_core::world_commit::CaptureRequest;
use molten_core::world_commit::RevisionRecheck;
use molten_core::world_commit::RootKind;
use molten_core::world_commit::WORLD_COMMIT_ARTIFACT_AUTH_PROFILE;
use molten_core::world_commit::WORLD_COMMIT_SCHEMA;
use molten_core::world_commit::WorldCommitCore;
use molten_core::world_commit::WorldCommitRef;
use molten_core::world_commit::compare_revision_rechecks;
use molten_core::world_commit::plan_capture;
use molten_preserves_core::identity::ContentRef;
use molten_preserves_core::identity::domain_ref;
use preserves::IOValue;

pub const CONTINUITY_WORLD_COMMIT_RECEIPT_SCHEMA: &str = "molten.world-commit.continuity-capture-receipt.v1";
pub const CONTINUITY_WORLD_COMMIT_DENIAL_SCHEMA: &str = "molten.world-commit.continuity-capture-denial.v1";

/// Continuity snapshot lineage category bound to `molten-world-commit-v1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ContinuitySnapshotKind {
    WorkspaceCheckpoint,
    MeshDropTransferRoot,
}

impl ContinuitySnapshotKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WorkspaceCheckpoint => "workspace-checkpoint",
            Self::MeshDropTransferRoot => "onix.mesh.drop.v1-transfer-root",
        }
    }
}

/// Verified observation of one Mantle CAS payload blob referenced by a Continuity snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MantleCasBlobObservation {
    pub blob_ref: String,
    pub bao_outboard_ref: Option<String>,
    pub byte_len: u64,
    pub is_present: bool,
    pub is_blake3_verified: bool,
    pub is_bao_verified: bool,
}

/// Verified observation of one Prolly subtree node reachable from the snapshot's Prolly state root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProllyNodeObservation {
    pub node_ref: String,
    pub is_present: bool,
    pub is_identity_verified: bool,
}

/// Complete input for fail-closed Continuity / Mesh Drop `WorldCommit` capture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuitySnapshotCaptureRequest {
    pub kind: ContinuitySnapshotKind,
    pub namespace_id: String,
    pub prolly_root_ref: String,
    pub prolly_nodes: Vec<ProllyNodeObservation>,
    pub mantle_blobs: Vec<MantleCasBlobObservation>,
    pub retention_cohort_ref: String,
    pub capture_request: CaptureRequest,
    pub rechecks: Vec<RevisionRecheck>,
}

/// Canonical published Continuity `WorldCommit` and commit receipt binding the Prolly root,
/// Mantle CAS blob closure, and retention cohort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalContinuityCommit {
    pub kind: ContinuitySnapshotKind,
    pub commit_ref: WorldCommitRef,
    pub core: WorldCommitCore,
    pub prolly_root_ref: String,
    pub mantle_blob_refs: Vec<String>,
    pub retention_cohort_ref: String,
    pub commit_value: IOValue,
    pub receipt_ref: String,
    pub receipt_value: IOValue,
}

/// Fail-closed denial reason emitted during Continuity snapshot capture or restore planning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContinuitySnapshotDenialKind {
    InvalidContentRef,
    MissingMantleCasClosure,
    MissingProllyClosure,
    ProllyRootMismatch,
    WorldCommitCoreDenied,
    RevisionFenceDrifted,
    IncompleteRestoreClosure,
    AuthorityOrSchemaDenied,
}

impl ContinuitySnapshotDenialKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidContentRef => "invalid-content-ref",
            Self::MissingMantleCasClosure => "missing-mantle-cas-closure",
            Self::MissingProllyClosure => "missing-prolly-closure",
            Self::ProllyRootMismatch => "prolly-root-mismatch",
            Self::WorldCommitCoreDenied => "world-commit-core-denied",
            Self::RevisionFenceDrifted => "revision-fence-drifted",
            Self::IncompleteRestoreClosure => "incomplete-restore-closure",
            Self::AuthorityOrSchemaDenied => "authority-or-schema-denied",
        }
    }
}

/// Canonical Preserves denial evidence returned whenever capture or restore planning fails closed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuitySnapshotDenial {
    pub kind: ContinuitySnapshotDenialKind,
    pub detail: String,
    pub receipt_ref: String,
    pub value: IOValue,
}

/// Validates closure, mutable revision fences, and typed Mantle CAS (BLAKE3 + Bao) references
/// before publishing a canonical `molten-world-commit-v1` Continuity snapshot commit.
// r[impl molten.world_commit.continuity_snapshot_retention]
// r[impl molten.world_commit.mantle_cas_gc_root_coordination]
pub fn capture_continuity_world_commit(
    request: &ContinuitySnapshotCaptureRequest,
) -> Result<CanonicalContinuityCommit, Box<ContinuitySnapshotDenial>> {
    let prolly_root = parse_blake3_ref(&request.prolly_root_ref, "prolly-root-ref")?;
    let cohort_ref = parse_blake3_ref(&request.retention_cohort_ref, "retention-cohort-ref")?;
    verify_prolly_closure(&request.prolly_nodes)?;
    let mantle_blob_refs = verify_mantle_cas_closure(&request.mantle_blobs)?;

    let plan = plan_capture(&request.capture_request).map_err(|issues| {
        Box::new(build_snapshot_denial(
            ContinuitySnapshotDenialKind::WorldCommitCoreDenied,
            &format!("world-commit capture plan denied: {issues:?}"),
        ))
    })?;
    verify_prolly_root_bound_in_core(&plan, prolly_root.as_str())?;

    let fence_cmp = compare_revision_rechecks(&plan, &request.rechecks);
    if !fence_cmp.current {
        return Err(Box::new(build_snapshot_denial(
            ContinuitySnapshotDenialKind::RevisionFenceDrifted,
            &format!("mutable revision fence drifted during capture: {:?}", fence_cmp.issues),
        )));
    }
    publish_canonical_commit(request, plan.core, prolly_root, cohort_ref, mantle_blob_refs)
}

fn publish_canonical_commit(
    request: &ContinuitySnapshotCaptureRequest,
    core: WorldCommitCore,
    prolly_root: ContentRef,
    cohort_ref: ContentRef,
    mantle_blob_refs: Vec<String>,
) -> Result<CanonicalContinuityCommit, Box<ContinuitySnapshotDenial>> {
    let commit_value = canonical_world_commit_core_value(&core);
    let commit_bytes = molten_preserves_shell::canonical_bytes(&commit_value).map_err(|err| {
        Box::new(build_snapshot_denial(
            ContinuitySnapshotDenialKind::WorldCommitCoreDenied,
            &format!("canonical world-commit encode failed: {err}"),
        ))
    })?;
    let commit_digest = domain_ref(WORLD_COMMIT_ARTIFACT_AUTH_PROFILE, &commit_bytes);
    let commit_ref = WorldCommitRef::new(commit_digest.as_str()).map_err(|err| {
        Box::new(build_snapshot_denial(
            ContinuitySnapshotDenialKind::InvalidContentRef,
            &format!("derived commit ref invalid: {err:?}"),
        ))
    })?;

    let receipt_value = canonical_capture_receipt_value(&CaptureReceiptInput {
        kind: request.kind,
        namespace_id: &request.namespace_id,
        commit_ref: commit_ref.as_str(),
        prolly_root_ref: prolly_root.as_str(),
        mantle_blob_refs: &mantle_blob_refs,
        retention_cohort_ref: cohort_ref.as_str(),
    });
    let receipt_ref = molten_preserves_shell::canonical_hash(&receipt_value).map_err(|err| {
        Box::new(build_snapshot_denial(
            ContinuitySnapshotDenialKind::WorldCommitCoreDenied,
            &format!("capture receipt hash failed: {err}"),
        ))
    })?;

    Ok(CanonicalContinuityCommit {
        kind: request.kind,
        commit_ref,
        core,
        prolly_root_ref: prolly_root.into_string(),
        mantle_blob_refs,
        retention_cohort_ref: cohort_ref.into_string(),
        commit_value,
        receipt_ref,
        receipt_value,
    })
}

fn verify_prolly_closure(nodes: &[ProllyNodeObservation]) -> Result<(), Box<ContinuitySnapshotDenial>> {
    if nodes.is_empty() {
        return Err(Box::new(build_snapshot_denial(
            ContinuitySnapshotDenialKind::MissingProllyClosure,
            "continuity snapshot requires verified Prolly subtree closure",
        )));
    }
    for node in nodes {
        parse_blake3_ref(&node.node_ref, "prolly-node-ref")?;
        if !node.is_present || !node.is_identity_verified {
            return Err(Box::new(build_snapshot_denial(
                ContinuitySnapshotDenialKind::MissingProllyClosure,
                &format!("Prolly subtree node {} missing or failed identity verification", node.node_ref),
            )));
        }
    }
    Ok(())
}

pub(super) fn verify_mantle_cas_closure(
    blobs: &[MantleCasBlobObservation],
) -> Result<Vec<String>, Box<ContinuitySnapshotDenial>> {
    if blobs.is_empty() {
        return Err(Box::new(build_snapshot_denial(
            ContinuitySnapshotDenialKind::MissingMantleCasClosure,
            "continuity snapshot requires at least one verified Mantle CAS blob",
        )));
    }
    let mut refs = Vec::with_capacity(blobs.len());
    for blob in blobs {
        let parsed = parse_blake3_ref(&blob.blob_ref, "mantle-cas-blob-ref")?;
        if let Some(bao) = blob.bao_outboard_ref.as_deref() {
            parse_blake3_ref(bao, "mantle-cas-bao-outboard-ref")?;
        }
        if !blob.is_present || !blob.is_blake3_verified || !blob.is_bao_verified {
            return Err(Box::new(build_snapshot_denial(
                ContinuitySnapshotDenialKind::MissingMantleCasClosure,
                &format!("Mantle CAS blob {} missing or failed BLAKE3/Bao verification", blob.blob_ref),
            )));
        }
        refs.push(parsed.into_string());
    }
    refs.sort();
    refs.dedup();
    Ok(refs)
}

fn verify_prolly_root_bound_in_core(
    plan: &CapturePlan,
    prolly_root_ref: &str,
) -> Result<(), Box<ContinuitySnapshotDenial>> {
    let durable = plan.core.roots.iter().find(|r| r.kind() == RootKind::DurableState);
    match durable {
        Some(root) if root.as_str() == prolly_root_ref => Ok(()),
        Some(root) => Err(Box::new(build_snapshot_denial(
            ContinuitySnapshotDenialKind::ProllyRootMismatch,
            &format!("durable-state root {} does not match prolly_root_ref {prolly_root_ref}", root.as_str()),
        ))),
        None => Err(Box::new(build_snapshot_denial(
            ContinuitySnapshotDenialKind::ProllyRootMismatch,
            "world-commit core is missing RootKind::DurableState for Prolly root binding",
        ))),
    }
}

fn parse_blake3_ref(raw: &str, label: &str) -> Result<ContentRef, Box<ContinuitySnapshotDenial>> {
    ContentRef::parse(raw).map_err(|err| {
        Box::new(build_snapshot_denial(
            ContinuitySnapshotDenialKind::InvalidContentRef,
            &format!("{label} must be canonical lowercase blake3 ref, got `{raw}`: {err}"),
        ))
    })
}

fn canonical_world_commit_core_value(core: &WorldCommitCore) -> IOValue {
    let parents = core.parents.iter().map(|p| molten_preserves_shell::string(p.as_str())).collect();
    let roots = core
        .roots
        .iter()
        .map(|r| {
            molten_preserves_shell::record("root", vec![
                molten_preserves_shell::string(r.kind().as_str()),
                molten_preserves_shell::string(r.as_str()),
            ])
        })
        .collect();
    let required = core
        .completeness
        .required_roots
        .iter()
        .map(|k| molten_preserves_shell::string(k.as_str()))
        .collect();
    molten_preserves_shell::record("molten-world-commit-v1", vec![
        molten_preserves_shell::string(WORLD_COMMIT_SCHEMA),
        field("version", molten_preserves_shell::string(core.version.as_str())),
        field("profile-kind", molten_preserves_shell::string(core.profile.kind.as_str())),
        field("profile-ref", molten_preserves_shell::string(core.profile.profile_ref.as_str())),
        field("parents", molten_preserves_shell::sequence(parents)),
        field("roots", molten_preserves_shell::sequence(roots)),
        field("completeness", molten_preserves_shell::sequence(required)),
    ])
}

struct CaptureReceiptInput<'a> {
    kind: ContinuitySnapshotKind,
    namespace_id: &'a str,
    commit_ref: &'a str,
    prolly_root_ref: &'a str,
    mantle_blob_refs: &'a [String],
    retention_cohort_ref: &'a str,
}

fn canonical_capture_receipt_value(input: &CaptureReceiptInput<'_>) -> IOValue {
    let blobs = input.mantle_blob_refs.iter().map(molten_preserves_shell::string).collect();
    molten_preserves_shell::record("continuity-world-commit-receipt-v1", vec![
        molten_preserves_shell::string(CONTINUITY_WORLD_COMMIT_RECEIPT_SCHEMA),
        field("kind", molten_preserves_shell::string(input.kind.as_str())),
        field("namespace-id", molten_preserves_shell::string(input.namespace_id)),
        field("commit-ref", molten_preserves_shell::string(input.commit_ref)),
        field("prolly-root-ref", molten_preserves_shell::string(input.prolly_root_ref)),
        field("mantle-blob-refs", molten_preserves_shell::sequence(blobs)),
        field("retention-cohort-ref", molten_preserves_shell::string(input.retention_cohort_ref)),
    ])
}

pub(super) fn build_snapshot_denial(kind: ContinuitySnapshotDenialKind, detail: &str) -> ContinuitySnapshotDenial {
    let value = molten_preserves_shell::record("continuity-world-commit-denial-v1", vec![
        molten_preserves_shell::string(CONTINUITY_WORLD_COMMIT_DENIAL_SCHEMA),
        field("kind", molten_preserves_shell::string(kind.as_str())),
        field("detail", molten_preserves_shell::string(detail)),
    ]);
    let receipt_ref = molten_preserves_shell::canonical_hash(&value).unwrap_or_else(|_| {
        domain_ref("molten.world-commit.continuity-denial-fallback.v1", detail.as_bytes()).into_string()
    });
    ContinuitySnapshotDenial {
        kind,
        detail: detail.to_string(),
        receipt_ref,
        value,
    }
}

pub(super) fn field(label: &'static str, value: IOValue) -> IOValue {
    molten_preserves_shell::record(label, vec![value])
}
