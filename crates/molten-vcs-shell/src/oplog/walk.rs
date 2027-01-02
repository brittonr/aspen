//! Bounded, symlink-rejecting directory walkers for Jujutsu op-store and working-copy trees.

pub(super) fn capture_dir_blobs(
    dir: &std::path::Path,
    root: &std::path::Path,
    existing_count: usize,
    store: &crate::store::AspenRepositoryStore,
) -> Result<Vec<(String, molten_vcs_core::ContentDigest)>, crate::store::RepositoryStoreError> {
    let mut out = Vec::with_capacity(64);
    let max_blob_bytes = crate::store::MAX_BLOB_BYTES as u64;
    let files = collect_regular_files(dir, "jj_op_store_depth", false)?;
    for path in files {
        let total_entries = existing_count.saturating_add(out.len());
        if total_entries >= molten_vcs_core::MAX_TREE_ENTRIES {
            return Err(crate::store::RepositoryStoreError::Model(molten_vcs_core::ModelError::PayloadTooLarge {
                kind: "jj_op_store_entries".to_string(),
                actual: total_entries.saturating_add(1),
                max: molten_vcs_core::MAX_TREE_ENTRIES,
            }));
        }
        let bytes = crate::store::read_regular_file_bounded(&path, max_blob_bytes, "jj_op_file")?;
        let digest = store.put_blob(&bytes)?;
        let rel = relative_unix_path(&path, root, "strip jj root prefix")?;
        out.push((rel, digest));
    }
    debug_assert!(existing_count.saturating_add(out.len()) <= molten_vcs_core::MAX_TREE_ENTRIES);
    debug_assert!(out.iter().all(|(rel, _)| !rel.is_empty()));
    Ok(out)
}

pub(super) fn scan_working_tree(
    dir: &std::path::Path,
    root: &std::path::Path,
    store: &crate::store::AspenRepositoryStore,
) -> Result<(Vec<molten_vcs_core::TreeEntry>, Vec<molten_vcs_core::ContentDigest>), crate::store::RepositoryStoreError>
{
    let mut entries_out = Vec::with_capacity(64);
    let mut registered_digests = Vec::with_capacity(64);
    let max_blob_bytes = crate::store::MAX_BLOB_BYTES as u64;
    let files = collect_regular_files(dir, "working_tree_depth", true)?;
    for path in files {
        if entries_out.len() >= molten_vcs_core::MAX_TREE_ENTRIES {
            return Err(crate::store::RepositoryStoreError::Model(molten_vcs_core::ModelError::PayloadTooLarge {
                kind: "tree_entries".to_string(),
                actual: entries_out.len().saturating_add(1),
                max: molten_vcs_core::MAX_TREE_ENTRIES,
            }));
        }
        let bytes = crate::store::read_regular_file_bounded(&path, max_blob_bytes, "working_copy_file")?;
        let digest = store.put_blob(&bytes)?;
        registered_digests.push(digest.clone());
        let rel = relative_unix_path(&path, root, "strip working copy root prefix")?;
        let tree_entry =
            molten_vcs_core::TreeEntry::new(rel, digest, molten_vcs_core::FileMode::Regular, bytes.len() as u64)?;
        entries_out.push(tree_entry);
    }
    debug_assert_eq!(entries_out.len(), registered_digests.len());
    debug_assert!(entries_out.len() <= molten_vcs_core::MAX_TREE_ENTRIES);
    Ok((entries_out, registered_digests))
}

fn collect_regular_files(
    dir: &std::path::Path,
    depth_kind: &str,
    skip_vcs_metadata: bool,
) -> Result<Vec<std::path::PathBuf>, crate::store::RepositoryStoreError> {
    let mut files = Vec::with_capacity(64);
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    let mut subdirs = Vec::with_capacity(64);
    while let Some((current_dir, depth)) = stack.pop() {
        let entries = read_sorted_dir(&current_dir, depth, depth_kind)?;
        subdirs.clear();
        for entry in entries {
            if skip_vcs_metadata {
                let file_name = entry.file_name();
                let name = file_name.to_string_lossy();
                if name == ".git" || name == ".jj" || name == ".aspen-workspace.json" {
                    continue;
                }
            }
            let path = entry.path();
            let meta = crate::vault::fs::read_non_symlink_metadata(&path)?;
            if meta.file_type().is_dir() {
                subdirs.push((path, depth.saturating_add(1)));
            } else if meta.file_type().is_file() {
                files.push(path);
            }
        }
        stack.extend(subdirs.drain(..).rev());
    }
    debug_assert!(stack.is_empty());
    debug_assert!(!depth_kind.is_empty());
    Ok(files)
}

fn read_sorted_dir(
    current_dir: &std::path::Path,
    depth: usize,
    depth_kind: &str,
) -> Result<Vec<std::fs::DirEntry>, crate::store::RepositoryStoreError> {
    if depth > crate::store::MAX_TRAVERSAL_DEPTH {
        return Err(crate::store::RepositoryStoreError::Model(molten_vcs_core::ModelError::PayloadTooLarge {
            kind: depth_kind.to_string(),
            actual: depth,
            max: crate::store::MAX_TRAVERSAL_DEPTH,
        }));
    }
    let dir_meta = std::fs::symlink_metadata(current_dir).map_err(|err| crate::store::RepositoryStoreError::Io {
        context: format!("symlink_metadata {}", current_dir.display()),
        message: err.to_string(),
    })?;
    if dir_meta.file_type().is_symlink() || !dir_meta.file_type().is_dir() {
        return Err(crate::store::RepositoryStoreError::SymlinkRejected {
            path: current_dir.display().to_string(),
        });
    }
    let mut entries: Vec<_> = std::fs::read_dir(current_dir)
        .map_err(|err| crate::store::RepositoryStoreError::Io {
            context: format!("read_dir {}", current_dir.display()),
            message: err.to_string(),
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| crate::store::RepositoryStoreError::Io {
            context: format!("read_dir entry {}", current_dir.display()),
            message: err.to_string(),
        })?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    debug_assert!(depth <= crate::store::MAX_TRAVERSAL_DEPTH);
    debug_assert!(dir_meta.file_type().is_dir());
    Ok(entries)
}

fn relative_unix_path(
    path: &std::path::Path,
    root: &std::path::Path,
    context: &str,
) -> Result<String, crate::store::RepositoryStoreError> {
    Ok(path
        .strip_prefix(root)
        .map_err(|err| crate::store::RepositoryStoreError::InvalidData {
            context: context.to_string(),
            message: err.to_string(),
        })?
        .to_string_lossy()
        .replace('\\', "/"))
}
