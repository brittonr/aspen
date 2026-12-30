//! Bounded, symlink-rejecting directory scanner for staging workspace overlay changes.

struct WorkspaceScanCtx<'a> {
    root: &'a std::path::Path,
    base_by_path: &'a std::collections::BTreeMap<String, molten_vcs_core::VcsTreeEntry>,
    store: &'a crate::store::AspenVcsStore,
    seen_paths: std::collections::BTreeSet<String>,
    upserts: Vec<(String, molten_vcs_core::VcsTreeEntry)>,
}

pub(super) fn scan_and_stage_workspace_changes(
    dir: &std::path::Path,
    root: &std::path::Path,
    base_by_path: &std::collections::BTreeMap<String, molten_vcs_core::VcsTreeEntry>,
    store: &crate::store::AspenVcsStore,
) -> Result<
    (
        std::collections::BTreeSet<String>,
        std::collections::BTreeMap<String, molten_vcs_core::VcsTreeEntry>,
    ),
    crate::store::VcsStoreError,
> {
    let mut ctx = WorkspaceScanCtx {
        root,
        base_by_path,
        store,
        seen_paths: std::collections::BTreeSet::new(),
        upserts: Vec::with_capacity(64),
    };
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    while let Some((current_dir, depth)) = stack.pop() {
        let entries = read_sorted_non_symlink_dir(&current_dir, depth)?;
        let mut subdirs = Vec::with_capacity(entries.len());
        for entry in entries {
            let name_os = entry.file_name();
            let name = name_os.to_string_lossy();
            if name == super::WORKSPACE_MANIFEST_FILENAME || name == ".git" || name == ".jj" {
                continue;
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
                stage_workspace_file(&path, &mut ctx)?;
            }
        }
        for sub in subdirs.into_iter().rev() {
            stack.push(sub);
        }
    }
    let upserts: std::collections::BTreeMap<String, molten_vcs_core::VcsTreeEntry> = ctx.upserts.into_iter().collect();
    Ok((ctx.seen_paths, upserts))
}

fn read_sorted_non_symlink_dir(
    current_dir: &std::path::Path,
    depth: usize,
) -> Result<Vec<std::fs::DirEntry>, crate::store::VcsStoreError> {
    if depth > crate::store::MAX_TRAVERSAL_DEPTH {
        return Err(crate::store::VcsStoreError::Model(molten_vcs_core::VcsModelError::PayloadTooLarge {
            kind: "workspace_depth".to_string(),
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

fn stage_workspace_file(
    path: &std::path::Path,
    ctx: &mut WorkspaceScanCtx<'_>,
) -> Result<(), crate::store::VcsStoreError> {
    if ctx.seen_paths.len() >= molten_vcs_core::MAX_TREE_ENTRIES {
        return Err(crate::store::VcsStoreError::Model(molten_vcs_core::VcsModelError::PayloadTooLarge {
            kind: "tree_entries".to_string(),
            actual: ctx.seen_paths.len().saturating_add(1),
            max: molten_vcs_core::MAX_TREE_ENTRIES,
        }));
    }
    let bytes = crate::store::read_regular_file_bounded(path, crate::store::MAX_BLOB_BYTES as u64, "workspace_file")?;
    let rel = path
        .strip_prefix(ctx.root)
        .map_err(|err| crate::store::VcsStoreError::InvalidData {
            context: "strip workspace root".to_string(),
            message: err.to_string(),
        })?
        .to_string_lossy()
        .replace('\\', "/");
    let digest = molten_vcs_core::VcsDigest::of_bytes(&bytes);
    let size_bytes = bytes.len() as u64;
    let is_unchanged = ctx
        .base_by_path
        .get(&rel)
        .is_some_and(|base_entry| base_entry.blob_digest == digest && base_entry.size_bytes == size_bytes);
    if !is_unchanged {
        let stored = ctx.store.put_blob(&bytes)?;
        let mode = ctx.base_by_path.get(&rel).map_or(molten_vcs_core::VcsFileMode::Regular, |e| e.mode);
        let tree_entry = molten_vcs_core::VcsTreeEntry::new(rel.clone(), stored, mode, size_bytes)?;
        ctx.upserts.push((rel.clone(), tree_entry));
    }
    ctx.seen_paths.insert(rel);
    Ok(())
}
