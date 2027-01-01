use molten_core::world_commit::CaptureRequest;
use molten_core::world_commit::RevisionRecheck;
use molten_core::world_commit::WorldCommitCore;
use molten_core::world_commit::WorldCommitRef;
use preserves::IOValue;

pub const CONTINUITY_WORLD_COMMIT_RECEIPT_SCHEMA: &str = "molten.world-commit.continuity-capture-receipt.v1";
pub const CONTINUITY_WORLD_COMMIT_DENIAL_SCHEMA: &str = "molten.world-commit.continuity-capture-denial.v1";

/// Continuity snapshot lineage category bound to `molten-world-commit-v1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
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
#[octet::sealed_enum]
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
