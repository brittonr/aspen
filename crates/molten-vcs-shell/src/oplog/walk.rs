//! Bounded, symlink-rejecting directory walkers for Jujutsu op-store and working-copy trees.

pub(super) fn capture_dir_blobs(
    dir: &std::path::Path,
    root: &std::path::Path,
    existing_count: usize,
    store: &crate::store::AspenVcsStore,
) -> Result<Vec<(String, molten_vcs_core::VcsDigest)>, crate::store::VcsStoreError> {
    let mut out = Vec::with_capacity(64);
    let max_blob_bytes = crate::store::MAX_BLOB_BYTES as u64;
    let files = collect_regular_files(dir, "jj_op_store_depth", false)?;
    for path in files {
        let total_entries = existing_count.saturating_add(out.len());
        if total_entries >= molten_vcs_core::MAX_TREE_ENTRIES {
            return Err(crate::store::VcsStoreError::Model(molten_vcs_core::VcsModelError::PayloadTooLarge {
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
    Ok(out)
}

pub(super) fn scan_working_tree(
    dir: &std::path::Path,
    root: &std::path::Path,
    store: &crate::store::AspenVcsStore,
) -> Result<(Vec<molten_vcs_core::VcsTreeEntry>, Vec<molten_vcs_core::VcsDigest>), crate::store::VcsStoreError> {
    let mut entries_out = Vec::with_capacity(64);
    let mut registered_digests = Vec::with_capacity(64);
    let max_blob_bytes = crate::store::MAX_BLOB_BYTES as u64;
    let files = collect_regular_files(dir, "working_tree_depth", true)?;
    for path in files {
        if entries_out.len() >= molten_vcs_core::MAX_TREE_ENTRIES {
            return Err(crate::store::VcsStoreError::Model(molten_vcs_core::VcsModelError::PayloadTooLarge {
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
            molten_vcs_core::VcsTreeEntry::new(rel, digest, molten_vcs_core::VcsFileMode::Regular, bytes.len() as u64)?;
        entries_out.push(tree_entry);
    }
    Ok((entries_out, registered_digests))
}

fn collect_regular_files(
    dir: &std::path::Path,
    depth_kind: &str,
    skip_vcs_metadata: bool,
) -> Result<Vec<std::path::PathBuf>, crate::store::VcsStoreError> {
    let mut files = Vec::with_capacity(64);
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    while let Some((current_dir, depth)) = stack.pop() {
        let entries = read_sorted_dir(&current_dir, depth, depth_kind)?;
        let mut subdirs = Vec::with_capacity(entries.len());
        for entry in entries {
            if skip_vcs_metadata {
                let file_name = entry.file_name();
                let name = file_name.to_string_lossy();
                if name == ".git" || name == ".jj" || name == ".aspen-workspace.json" {
                    continue;
                }
            }
            let path = entry.path();
            let meta = std::fs::symlink_metadata(&path).map_err(|err| crate::store::VcsStoreError::Io {
                context: format!("symlink_metadata {}", path.display()),
                message: err.to_string(),
            })?;
            if meta.file_type().is_symlink() {
                return Err(crate::store::VcsStoreError::SymlinkRejected {
                    path: path.display().to_string(),
                });
            }
            if meta.file_type().is_dir() {
                subdirs.push((path, depth.saturating_add(1)));
            } else if meta.file_type().is_file() {
                files.push(path);
            }
        }
        for sub in subdirs.into_iter().rev() {
            stack.push(sub);
        }
    }
    Ok(files)
}

fn read_sorted_dir(
    current_dir: &std::path::Path,
    depth: usize,
    depth_kind: &str,
) -> Result<Vec<std::fs::DirEntry>, crate::store::VcsStoreError> {
    if depth > crate::store::MAX_TRAVERSAL_DEPTH {
        return Err(crate::store::VcsStoreError::Model(molten_vcs_core::VcsModelError::PayloadTooLarge {
            kind: depth_kind.to_string(),
            actual: depth,
            max: crate::store::MAX_TRAVERSAL_DEPTH,
        }));
    }
    let dir_meta = std::fs::symlink_metadata(current_dir).map_err(|err| crate::store::VcsStoreError::Io {
        context: format!("symlink_metadata {}", current_dir.display()),
        message: err.to_string(),
    })?;
    if dir_meta.file_type().is_symlink() || !dir_meta.file_type().is_dir() {
        return Err(crate::store::VcsStoreError::SymlinkRejected {
            path: current_dir.display().to_string(),
        });
    }
    let mut entries: Vec<_> = std::fs::read_dir(current_dir)
        .map_err(|err| crate::store::VcsStoreError::Io {
            context: format!("read_dir {}", current_dir.display()),
            message: err.to_string(),
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| crate::store::VcsStoreError::Io {
            context: format!("read_dir entry {}", current_dir.display()),
            message: err.to_string(),
        })?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    Ok(entries)
}

fn relative_unix_path(
    path: &std::path::Path,
    root: &std::path::Path,
    context: &str,
) -> Result<String, crate::store::VcsStoreError> {
    Ok(path
        .strip_prefix(root)
        .map_err(|err| crate::store::VcsStoreError::InvalidData {
            context: context.to_string(),
            message: err.to_string(),
        })?
        .to_string_lossy()
        .replace('\\', "/"))
}
