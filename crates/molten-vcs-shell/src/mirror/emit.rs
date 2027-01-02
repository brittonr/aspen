/// Materializes a verified ref tree from Aspen CAS back to `target_dir`, refusing symlinks and
/// failing closed on any BLAKE3 blob/tree/commit integrity mismatch.
pub fn export_git_ref(
    target: molten_vcs_core::RefKey<'_>,
    target_dir: &std::path::Path,
    store: &crate::store::AspenRepositoryStore,
) -> Result<super::receipts::ExportTreeReceiptV1, crate::store::RepositoryStoreError> {
    molten_vcs_core::validate_repo_name(target.repo)?;
    molten_vcs_core::validate_ref_name(target.ref_name)?;
    let Some(ref_rec) = store.state().get_ref(target) else {
        return Err(crate::store::RepositoryStoreError::RefNotFound {
            repo: target.repo.to_string(),
            ref_name: target.ref_name.to_string(),
        });
    };
    export_commit_tree(target, &ref_rec.commit_digest, target_dir, store)
}

/// Materializes a verified commit's tree from Aspen CAS to `target_dir`.
pub fn export_commit_tree(
    target: molten_vcs_core::RefKey<'_>,
    commit_digest: &molten_vcs_core::ContentDigest,
    target_dir: &std::path::Path,
    store: &crate::store::AspenRepositoryStore,
) -> Result<super::receipts::ExportTreeReceiptV1, crate::store::RepositoryStoreError> {
    let commit = store.get_commit(commit_digest)?;
    let tree = store.get_tree(&commit.tree_digest)?;
    crate::store::ensure_dir_no_symlink(target_dir)?;

    let mut files_exported = 0u64;
    let mut bytes_exported = 0u64;

    for entry in &tree.entries {
        if entry.mode == molten_vcs_core::FileMode::Symlink {
            return Err(crate::store::RepositoryStoreError::SymlinkRejected {
                path: entry.path.clone(),
            });
        }
        let bytes = store.get_blob(&entry.blob_digest)?;
        if bytes.len() as u64 != entry.size_bytes {
            return Err(crate::store::RepositoryStoreError::InvalidData {
                context: format!("export {}", entry.path),
                message: format!("blob length {} does not match tree entry size {}", bytes.len(), entry.size_bytes),
            });
        }
        crate::store::write_verified_file(target_dir, &entry.path, &bytes)?;
        files_exported = files_exported.saturating_add(1);
        bytes_exported = bytes_exported.saturating_add(entry.size_bytes);
    }

    debug_assert_eq!(u64::try_from(tree.entries.len()).ok(), Some(files_exported));
    debug_assert_eq!(commit.commit_digest, *commit_digest);
    Ok(super::receipts::ExportTreeReceiptV1 {
        schema: "aspen.vcs.export-tree-receipt.v1".to_string(),
        repo: target.repo.to_string(),
        ref_name: target.ref_name.to_string(),
        commit_digest: commit.commit_digest,
        tree_digest: tree.digest,
        files_exported,
        bytes_exported,
    })
}
