use std::path::Path;

use molten_vcs_core::VcsDigest;
use molten_vcs_core::VcsFileMode;
use molten_vcs_core::validate_ref_name;
use molten_vcs_core::validate_repo_name;

use super::receipts::ExportTreeReceiptV1;
use crate::store::AspenVcsStore;
use crate::store::VcsStoreError;
use crate::store::ensure_dir_no_symlink;
use crate::store::write_verified_file;

/// Materializes a verified ref tree from Aspen CAS back to `target_dir`, refusing symlinks and
/// failing closed on any BLAKE3 blob/tree/commit integrity mismatch.
pub fn export_git_ref(
    repo_name: &str,
    ref_name: &str,
    target_dir: &Path,
    store: &AspenVcsStore,
) -> Result<ExportTreeReceiptV1, VcsStoreError> {
    validate_repo_name(repo_name)?;
    validate_ref_name(ref_name)?;
    let Some(ref_rec) = store.state().get_ref(repo_name, ref_name) else {
        return Err(VcsStoreError::RefNotFound {
            repo: repo_name.to_string(),
            ref_name: ref_name.to_string(),
        });
    };
    export_commit_tree(repo_name, ref_name, &ref_rec.commit_digest, target_dir, store)
}

/// Materializes a verified commit's tree from Aspen CAS to `target_dir`.
pub fn export_commit_tree(
    repo_name: &str,
    ref_name: &str,
    commit_digest: &VcsDigest,
    target_dir: &Path,
    store: &AspenVcsStore,
) -> Result<ExportTreeReceiptV1, VcsStoreError> {
    let commit = store.get_commit(commit_digest)?;
    let tree = store.get_tree(&commit.tree_digest)?;
    ensure_dir_no_symlink(target_dir)?;

    let mut files_exported = 0u64;
    let mut bytes_exported = 0u64;

    for entry in &tree.entries {
        if entry.mode == VcsFileMode::Symlink {
            return Err(VcsStoreError::SymlinkRejected {
                path: entry.path.clone(),
            });
        }
        let bytes = store.get_blob(&entry.blob_digest)?;
        if bytes.len() as u64 != entry.size_bytes {
            return Err(VcsStoreError::InvalidData {
                context: format!("export {}", entry.path),
                message: format!("blob length {} does not match tree entry size {}", bytes.len(), entry.size_bytes),
            });
        }
        write_verified_file(target_dir, &entry.path, &bytes)?;
        files_exported = files_exported.saturating_add(1);
        bytes_exported = bytes_exported.saturating_add(entry.size_bytes);
    }

    Ok(ExportTreeReceiptV1 {
        schema: "aspen.vcs.export-tree-receipt.v1".to_string(),
        repo: repo_name.to_string(),
        ref_name: ref_name.to_string(),
        commit_digest: commit.commit_digest,
        tree_digest: tree.digest,
        files_exported,
        bytes_exported,
    })
}
