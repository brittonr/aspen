const MIGRATION_RECEIPT_DOMAIN: &[u8] = b"aspen.vcs.migration-receipt.v1\0";
pub(super) const FLEET_RECEIPT_DOMAIN: &[u8] = b"aspen.vcs.fleet-migration-receipt.v1\0";

/// Canonical receipt emitted by [`super::import_git_repo`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct MigrationReceiptV1 {
    pub schema: String,
    pub repo: String,
    pub commits_imported: u64,
    pub trees_imported: u64,
    pub blobs_imported: u64,
    pub refs_imported: u64,
    pub cobs_imported: u64,
    pub state_digest: molten_vcs_core::ContentDigest,
    pub receipt_digest: molten_vcs_core::ContentDigest,
}

pub(super) struct MigrationCounts {
    pub(super) commits_imported: u64,
    pub(super) trees_imported: u64,
    pub(super) blobs_imported: u64,
    pub(super) refs_imported: u64,
    pub(super) cobs_imported: u64,
}

impl MigrationReceiptV1 {
    pub(super) fn build(repo: String, counts: MigrationCounts, state_digest: molten_vcs_core::ContentDigest) -> Self {
        let MigrationCounts {
            commits_imported,
            trees_imported,
            blobs_imported,
            refs_imported,
            cobs_imported,
        } = counts;
        let receipt_digest = molten_vcs_core::ContentDigest::of_domain_parts(MIGRATION_RECEIPT_DOMAIN, &[
            repo.as_bytes(),
            &commits_imported.to_le_bytes(),
            &trees_imported.to_le_bytes(),
            &blobs_imported.to_le_bytes(),
            &refs_imported.to_le_bytes(),
            &cobs_imported.to_le_bytes(),
            state_digest.as_str().as_bytes(),
        ]);
        debug_assert!(!repo.is_empty());
        debug_assert!(!receipt_digest.as_str().is_empty());
        Self {
            schema: "aspen.vcs.migration-receipt.v1".to_string(),
            repo,
            commits_imported,
            trees_imported,
            blobs_imported,
            refs_imported,
            cobs_imported,
            state_digest,
            receipt_digest,
        }
    }
}

/// Canonical receipt emitted by batch fleet migration (`aspen-vcs migrate-fleet`).
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct FleetMigrationReceiptV1 {
    pub schema: String,
    pub repos: Vec<MigrationReceiptV1>,
    pub total_commits: u64,
    pub total_blobs: u64,
    pub total_refs: u64,
    pub total_cobs: u64,
    pub final_state_digest: molten_vcs_core::ContentDigest,
    pub receipt_digest: molten_vcs_core::ContentDigest,
}

/// Receipt returned by [`super::export_git_ref`] and [`super::export_commit_tree`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct ExportTreeReceiptV1 {
    pub schema: String,
    pub repo: String,
    pub ref_name: String,
    pub commit_digest: molten_vcs_core::ContentDigest,
    pub tree_digest: molten_vcs_core::ContentDigest,
    pub files_exported: u64,
    pub bytes_exported: u64,
}
