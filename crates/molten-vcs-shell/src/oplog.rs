//! Jujutsu (`jj`) shared operation-log and working-copy sync bridge backed by Aspen CAS +
//! [`VcsStateMachine`].
//!
//! Captures `.jj/repo/op_store` / `.jj/repo/op_heads` metadata and the current working-copy file
//! tree into content-addressed BLAKE3 blobs and appends an immutable `AppendJjOp` entry without
//! syncing `.git/` over Syncthing.

const JJ_VIEW_DOMAIN: &[u8] = b"aspen.vcs.jj.view.v1\0";
const JJ_OP_DOMAIN: &[u8] = b"aspen.vcs.jj.op.v1\0";

/// Receipt emitted by [`sync_jj_repo`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct JjSyncReceiptV1 {
    pub schema: String,
    pub repo: String,
    pub origin_node: String,
    pub op_id: molten_vcs_core::VcsDigest,
    pub parent_ops: Vec<molten_vcs_core::VcsDigest>,
    pub view_digest: molten_vcs_core::VcsDigest,
    pub working_copy_commit: molten_vcs_core::VcsDigest,
    pub working_copy_tree: molten_vcs_core::VcsDigest,
    pub op_store_blobs_captured: u64,
    pub working_copy_files_captured: u64,
    pub op_heads: std::collections::BTreeSet<molten_vcs_core::VcsDigest>,
}

/// Captures a repository's `.jj/repo/{op_store,op_heads}` state and working-copy tree into Aspen
/// CAS + `AppendJjOp`, returning a deterministic [`JjSyncReceiptV1`].
pub fn sync_jj_repo(
    repo_name: &str,
    repo_dir: &std::path::Path,
    origin_node: &str,
    timestamp_epoch: u64,
    store: &mut crate::store::AspenVcsStore,
) -> Result<JjSyncReceiptV1, crate::store::VcsStoreError> {
    molten_vcs_core::validate_repo_name(repo_name)?;
    molten_vcs_core::validate_identifier("origin_node", origin_node)?;
    crate::store::reject_if_symlink(repo_dir)?;

    let mut op_store_entries: Vec<(String, molten_vcs_core::VcsDigest)> = Vec::new();
    let mut op_store_blobs_captured = 0u64;
    let dot_jj = repo_dir.join(".jj");
    crate::store::reject_if_symlink(&dot_jj)?;
    if dot_jj.is_dir() {
        let jj_repo_dir = dot_jj.join("repo");
        crate::store::reject_if_symlink(&jj_repo_dir)?;
        if jj_repo_dir.is_dir() {
            for subdir in ["op_heads", "op_store"] {
                let sub = jj_repo_dir.join(subdir);
                crate::store::reject_if_symlink(&sub)?;
                if sub.is_dir() {
                    let batch = capture_dir_blobs(&sub, &jj_repo_dir, op_store_entries.len(), store)?;
                    op_store_blobs_captured = op_store_blobs_captured.saturating_add(batch.len() as u64);
                    op_store_entries.extend(batch);
                }
            }
        }
    }
    op_store_entries.sort_by(|a, b| a.0.cmp(&b.0));

    // Capture the working-copy files (excluding `.git`, `.jj`, and `.aspen-workspace.json`).
    let (wc_entries, mut registered_digests) = scan_working_tree(repo_dir, repo_dir, store)?;
    let working_copy_files_captured = wc_entries.len() as u64;
    let wc_tree = molten_vcs_core::VcsTree::from_entries(wc_entries)?;
    let wc_tree_digest = store.put_tree(&wc_tree)?;

    let parent_ops: Vec<molten_vcs_core::VcsDigest> = store.state().jj_op_heads(repo_name).into_iter().collect();
    let parent_commits: Vec<molten_vcs_core::VcsDigest> = parent_ops
        .iter()
        .filter_map(|op_id| {
            store
                .state()
                .jj_ops
                .get(repo_name)
                .and_then(|log| log.operations.get(op_id))
                .map(|op| op.working_copy_commit.clone())
        })
        .collect();

    let wc_commit = molten_vcs_core::VcsCommit::new(molten_vcs_core::VcsRevisionDraft {
        parents: parent_commits,
        tree_digest: wc_tree_digest.clone(),
        author: format!("jj-sync@{origin_node}"),
        timestamp_epoch,
        message: format!("jj working copy snapshot from {origin_node}"),
        git_oid: None,
    })?;
    let wc_commit_digest = store.put_commit(&wc_commit)?;

    // Compute canonical `view_digest` over op_store metadata + working-copy tree digest.
    let mut view_hasher = blake3::Hasher::new();
    view_hasher.update(JJ_VIEW_DOMAIN);
    view_hasher.update(wc_tree_digest.as_str().as_bytes());
    view_hasher.update(&(op_store_entries.len() as u64).to_le_bytes());
    for (rel, digest) in &op_store_entries {
        view_hasher.update(&(rel.len() as u64).to_le_bytes());
        view_hasher.update(rel.as_bytes());
        view_hasher.update(digest.as_str().as_bytes());
        registered_digests.push(digest.clone());
    }
    let view_digest = molten_vcs_core::VcsDigest::parse(view_hasher.finalize().to_hex().as_str())?;

    // Compute deterministic, length-prefixed `op_id`.
    let mut op_parts: Vec<&[u8]> = Vec::with_capacity(4 + parent_ops.len());
    op_parts.push(repo_name.as_bytes());
    op_parts.push(origin_node.as_bytes());
    op_parts.push(view_digest.as_str().as_bytes());
    op_parts.push(wc_commit_digest.as_str().as_bytes());
    for parent in &parent_ops {
        op_parts.push(parent.as_str().as_bytes());
    }
    let op_id = molten_vcs_core::VcsDigest::of_domain_parts(JJ_OP_DOMAIN, &op_parts);

    if !registered_digests.is_empty() {
        store.apply_command(molten_vcs_core::VcsCommand::RegisterObjects {
            digests: registered_digests,
        })?;
    }
    store.apply_command(molten_vcs_core::VcsCommand::RegisterCommit { commit: wc_commit })?;
    store.apply_command(molten_vcs_core::VcsCommand::AppendJjOp {
        repo: repo_name.to_string(),
        op_id: op_id.clone(),
        parent_ops: parent_ops.clone(),
        view_digest: view_digest.clone(),
        working_copy_commit: wc_commit_digest.clone(),
        origin_node: origin_node.to_string(),
    })?;

    let op_heads = store.state().jj_op_heads(repo_name);
    Ok(JjSyncReceiptV1 {
        schema: "aspen.vcs.jj-sync-receipt.v1".to_string(),
        repo: repo_name.to_string(),
        origin_node: origin_node.to_string(),
        op_id,
        parent_ops,
        view_digest,
        working_copy_commit: wc_commit_digest,
        working_copy_tree: wc_tree_digest,
        op_store_blobs_captured,
        working_copy_files_captured,
        op_heads,
    })
}

/// Materializes the working-copy tree of a recorded `jj` operation onto another host's
/// `target_dir`.
pub fn materialize_jj_op(
    repo_name: &str,
    op_id: &molten_vcs_core::VcsDigest,
    target_dir: &std::path::Path,
    store: &crate::store::AspenVcsStore,
) -> Result<crate::git_bridge::ExportTreeReceiptV1, crate::store::VcsStoreError> {
    let Some(op) = store.state().jj_ops.get(repo_name).and_then(|log| log.operations.get(op_id)) else {
        return Err(crate::store::VcsStoreError::ObjectNotFound {
            object_kind: "jj_op",
            digest: op_id.to_string(),
        });
    };
    let pseudo_ref = format!("refs/jj/ops/{}", op_id.as_str());
    crate::git_bridge::export_commit_tree(repo_name, &pseudo_ref, &op.working_copy_commit, target_dir, store)
}

fn capture_dir_blobs(
    dir: &std::path::Path,
    root: &std::path::Path,
    existing_count: usize,
    store: &crate::store::AspenVcsStore,
) -> Result<Vec<(String, molten_vcs_core::VcsDigest)>, crate::store::VcsStoreError> {
    let mut out = Vec::with_capacity(64);
    let max_blob_bytes = crate::store::MAX_BLOB_BYTES as u64;
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    while let Some((current_dir, depth)) = stack.pop() {
        if depth > crate::store::MAX_TRAVERSAL_DEPTH {
            return Err(crate::store::VcsStoreError::Model(molten_vcs_core::VcsModelError::PayloadTooLarge {
                kind: "jj_op_store_depth".to_string(),
                actual: depth,
                max: crate::store::MAX_TRAVERSAL_DEPTH,
            }));
        }
        let dir_meta = std::fs::symlink_metadata(&current_dir).map_err(|err| crate::store::VcsStoreError::Io {
            context: format!("symlink_metadata {}", current_dir.display()),
            message: err.to_string(),
        })?;
        if dir_meta.file_type().is_symlink() || !dir_meta.file_type().is_dir() {
            return Err(crate::store::VcsStoreError::SymlinkRejected {
                path: current_dir.display().to_string(),
            });
        }
        let mut entries: Vec<_> = std::fs::read_dir(&current_dir)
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

        let mut subdirs = Vec::with_capacity(entries.len());
        for entry in entries {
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
                let rel = path
                    .strip_prefix(root)
                    .map_err(|err| crate::store::VcsStoreError::InvalidData {
                        context: "strip jj root prefix".to_string(),
                        message: err.to_string(),
                    })?
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, digest));
            }
        }
        for sub in subdirs.into_iter().rev() {
            stack.push(sub);
        }
    }
    Ok(out)
}

fn scan_working_tree(
    dir: &std::path::Path,
    root: &std::path::Path,
    store: &crate::store::AspenVcsStore,
) -> Result<(Vec<molten_vcs_core::VcsTreeEntry>, Vec<molten_vcs_core::VcsDigest>), crate::store::VcsStoreError> {
    let mut entries_out = Vec::with_capacity(64);
    let mut registered_digests = Vec::with_capacity(64);
    let max_blob_bytes = crate::store::MAX_BLOB_BYTES as u64;
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    while let Some((current_dir, depth)) = stack.pop() {
        if depth > crate::store::MAX_TRAVERSAL_DEPTH {
            return Err(crate::store::VcsStoreError::Model(molten_vcs_core::VcsModelError::PayloadTooLarge {
                kind: "working_tree_depth".to_string(),
                actual: depth,
                max: crate::store::MAX_TRAVERSAL_DEPTH,
            }));
        }
        let dir_meta = std::fs::symlink_metadata(&current_dir).map_err(|err| crate::store::VcsStoreError::Io {
            context: format!("symlink_metadata {}", current_dir.display()),
            message: err.to_string(),
        })?;
        if dir_meta.file_type().is_symlink() || !dir_meta.file_type().is_dir() {
            return Err(crate::store::VcsStoreError::SymlinkRejected {
                path: current_dir.display().to_string(),
            });
        }
        let mut entries: Vec<_> = std::fs::read_dir(&current_dir)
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

        let mut subdirs = Vec::with_capacity(entries.len());
        for entry in entries {
            let file_name = entry.file_name();
            let name = file_name.to_string_lossy();
            if name == ".git" || name == ".jj" || name == ".aspen-workspace.json" {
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
                let rel = path
                    .strip_prefix(root)
                    .map_err(|err| crate::store::VcsStoreError::InvalidData {
                        context: "strip working copy root prefix".to_string(),
                        message: err.to_string(),
                    })?
                    .to_string_lossy()
                    .replace('\\', "/");
                let tree_entry = molten_vcs_core::VcsTreeEntry::new(
                    rel,
                    digest,
                    molten_vcs_core::VcsFileMode::Regular,
                    bytes.len() as u64,
                )?;
                entries_out.push(tree_entry);
            }
        }
        for sub in subdirs.into_iter().rev() {
            stack.push(sub);
        }
    }
    Ok((entries_out, registered_digests))
}
