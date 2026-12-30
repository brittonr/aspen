//! Copy-on-write agent workspace materializer backed by Aspen CAS + [`VcsStateMachine`].
//!
//! Materializes an immutable `VcsCommit` tree directly from BLAKE3 CAS (zero `git clone` / SSH),
//! tracks modified/added/deleted files as a compact [`molten_vcs_core::OverlayDelta`], flushes only
//! changed blobs back to CAS, and enforces monotonic lease fencing + expiration inside
//! [`VcsStateMachine`].

/// Manifest file written inside materialized workspaces (excluded from overlay scans).
pub const WORKSPACE_MANIFEST_FILENAME: &str = ".aspen-workspace.json";
/// Maximum size in bytes of `.aspen-workspace.json` (64 KiB).
pub const MAX_WORKSPACE_MANIFEST_BYTES: usize = 64 * 1024;

/// Durable manifest recorded inside a materialized agent workspace.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct WorkspaceManifest {
    pub schema: String,
    pub workspace_id: String,
    pub repo: String,
    pub base_ref: String,
    pub base_commit: molten_vcs_core::VcsDigest,
    pub base_tree: molten_vcs_core::VcsDigest,
    pub agent_id: String,
    pub fence_token: u64,
    pub acquired_tick: u64,
    pub expires_at_tick: u64,
}

/// Receipt emitted by [`flush_workspace`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct FlushWorkspaceReceiptV1 {
    pub schema: String,
    pub workspace_id: String,
    pub repo: String,
    pub agent_id: String,
    pub fence_token: u64,
    pub base_commit: molten_vcs_core::VcsDigest,
    pub new_commit: molten_vcs_core::VcsDigest,
    pub new_tree: molten_vcs_core::VcsDigest,
    pub upserts_count: usize,
    pub deletes_count: usize,
}

/// Receipt emitted by [`reap_workspaces`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct ReapWorkspacesReceiptV1 {
    pub schema: String,
    pub now_tick: u64,
    pub expired_workspace_ids: Vec<String>,
}

/// Parameters for materializing a lease-fenced copy-on-write agent directory.
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
pub struct LeaseProvisionRequest<'a> {
    pub repo_name: &'a str,
    pub ref_name: &'a str,
    pub agent_id: &'a str,
    pub now_tick: u64,
    pub lease_ttl_ticks: u64,
    pub dir: &'a std::path::Path,
}

/// Creates a copy-on-write agent workspace for `(repo_name, ref_name)` with an auto-generated
/// deterministic `workspace_id`.
pub fn create_workspace(
    request: &LeaseProvisionRequest<'_>,
    store: &mut crate::store::AspenVcsStore,
) -> Result<WorkspaceManifest, crate::store::VcsStoreError> {
    let next_seq = store.state().next_fence_token.saturating_add(1);
    let workspace_id = format!("ws-{}-{next_seq}", request.agent_id);
    create_workspace_with_id(&workspace_id, request, store)
}

/// Creates a copy-on-write agent workspace under an explicit `workspace_id`.
pub fn create_workspace_with_id(
    workspace_id: &str,
    request: &LeaseProvisionRequest<'_>,
    store: &mut crate::store::AspenVcsStore,
) -> Result<WorkspaceManifest, crate::store::VcsStoreError> {
    let LeaseProvisionRequest {
        repo_name,
        ref_name,
        agent_id,
        now_tick,
        lease_ttl_ticks,
        dir: workspace_dir,
    } = *request;
    molten_vcs_core::validate_identifier("workspace_id", workspace_id)?;
    molten_vcs_core::validate_repo_name(repo_name)?;
    molten_vcs_core::validate_ref_name(ref_name)?;
    molten_vcs_core::validate_identifier("agent_id", agent_id)?;

    let Some(ref_rec) = store.state().get_ref(repo_name, ref_name) else {
        return Err(crate::store::VcsStoreError::RefNotFound {
            repo: repo_name.to_string(),
            ref_name: ref_name.to_string(),
        });
    };
    let base_commit_digest = ref_rec.commit_digest.clone();
    let base_commit = store.get_commit(&base_commit_digest)?;
    let base_tree_digest = base_commit.tree_digest.clone();

    let receipt = store.apply_command(molten_vcs_core::VcsCommand::AcquireWorkspaceLease {
        workspace_id: workspace_id.to_string(),
        repo: repo_name.to_string(),
        base_ref: ref_name.to_string(),
        base_commit: base_commit_digest.clone(),
        agent_id: agent_id.to_string(),
        now_tick,
        lease_ttl_ticks,
    })?;
    let (fence_token, expires_at_tick) = match receipt.outcome {
        molten_vcs_core::VcsApplyOutcome::WorkspaceLeaseAcquired {
            fence_token,
            expires_at_tick,
            ..
        } => (fence_token, expires_at_tick),
        other => {
            return Err(crate::store::VcsStoreError::InvalidData {
                context: "AcquireWorkspaceLease outcome".to_string(),
                message: format!("unexpected outcome: {other:?}"),
            });
        }
    };

    crate::git_bridge::export_commit_tree(repo_name, ref_name, &base_commit_digest, workspace_dir, store)?;

    let manifest = WorkspaceManifest {
        schema: "aspen.vcs.workspace-manifest.v1".to_string(),
        workspace_id: workspace_id.to_string(),
        repo: repo_name.to_string(),
        base_ref: ref_name.to_string(),
        base_commit: base_commit_digest,
        base_tree: base_tree_digest,
        agent_id: agent_id.to_string(),
        fence_token,
        acquired_tick: now_tick,
        expires_at_tick,
    };
    let manifest_bytes =
        serde_json::to_vec_pretty(&manifest).map_err(|err| crate::store::VcsStoreError::InvalidData {
            context: "encode workspace manifest".to_string(),
            message: err.to_string(),
        })?;
    crate::store::write_verified_file(workspace_dir, WORKSPACE_MANIFEST_FILENAME, &manifest_bytes)?;
    Ok(manifest)
}

/// Scans `workspace_dir` against its base tree, flushes modified/added blobs to CAS as an
/// [`molten_vcs_core::OverlayDelta`], enforces lease validity & fence token in [`VcsStateMachine`],
/// and records a new [`molten_vcs_core::VcsCommit`].
pub fn flush_workspace(
    workspace_id: &str,
    workspace_dir: &std::path::Path,
    commit_msg: &str,
    now_tick: u64,
    store: &mut crate::store::AspenVcsStore,
) -> Result<FlushWorkspaceReceiptV1, crate::store::VcsStoreError> {
    molten_vcs_core::validate_identifier("workspace_id", workspace_id)?;
    crate::store::reject_if_symlink(workspace_dir)?;

    let manifest_path = workspace_dir.join(WORKSPACE_MANIFEST_FILENAME);
    let manifest_bytes = crate::store::read_regular_file_bounded(
        &manifest_path,
        MAX_WORKSPACE_MANIFEST_BYTES as u64,
        "workspace_manifest",
    )?;
    let manifest: WorkspaceManifest =
        serde_json::from_slice(&manifest_bytes).map_err(|err| crate::store::VcsStoreError::InvalidData {
            context: "decode workspace manifest".to_string(),
            message: err.to_string(),
        })?;
    if manifest.workspace_id != workspace_id {
        return Err(crate::store::VcsStoreError::InvalidData {
            context: "workspace manifest check".to_string(),
            message: format!("manifest workspace_id `{}` != requested `{workspace_id}`", manifest.workspace_id),
        });
    }

    // Validate against the authoritative VirtualWorkspaceLease BEFORE scanning or writing CAS!
    let lease = store
        .state()
        .workspaces
        .get(workspace_id)
        .ok_or_else(|| {
            crate::store::VcsStoreError::State(molten_vcs_core::VcsStateError::WorkspaceNotFound {
                workspace_id: workspace_id.to_string(),
            })
        })?
        .clone();
    if !lease.active {
        return Err(crate::store::VcsStoreError::State(molten_vcs_core::VcsStateError::WorkspaceInactive {
            workspace_id: workspace_id.to_string(),
        }));
    }
    if lease.agent_id != manifest.agent_id {
        return Err(crate::store::VcsStoreError::State(molten_vcs_core::VcsStateError::WorkspaceOwnerMismatch {
            workspace_id: workspace_id.to_string(),
            expected_agent: lease.agent_id,
            actual_agent: manifest.agent_id,
        }));
    }
    if lease.fence_token != manifest.fence_token {
        return Err(crate::store::VcsStoreError::State(molten_vcs_core::VcsStateError::StaleFenceToken {
            workspace_id: workspace_id.to_string(),
            expected: lease.fence_token,
            actual: manifest.fence_token,
        }));
    }
    if now_tick >= lease.expires_at_tick {
        return Err(crate::store::VcsStoreError::State(molten_vcs_core::VcsStateError::WorkspaceLeaseExpired {
            workspace_id: workspace_id.to_string(),
            expires_at_tick: lease.expires_at_tick,
            now_tick,
        }));
    }
    if manifest.repo != lease.repo {
        return Err(crate::store::VcsStoreError::InvalidData {
            context: "workspace manifest check".to_string(),
            message: format!("manifest repo `{}` != authoritative lease repo `{}`", manifest.repo, lease.repo),
        });
    }
    if manifest.base_commit != lease.base_commit {
        return Err(crate::store::VcsStoreError::InvalidData {
            context: "workspace manifest check".to_string(),
            message: format!(
                "manifest base_commit `{}` != authoritative lease base_commit `{}`",
                manifest.base_commit, lease.base_commit
            ),
        });
    }
    let authoritative_base_tree = store.get_commit(&lease.base_commit)?.tree_digest;
    if manifest.base_tree != authoritative_base_tree {
        return Err(crate::store::VcsStoreError::InvalidData {
            context: "workspace manifest check".to_string(),
            message: format!(
                "manifest base_tree `{}` != authoritative commit tree `{authoritative_base_tree}`",
                manifest.base_tree
            ),
        });
    }

    let base_tree = store.get_tree(&authoritative_base_tree)?;
    let base_by_path: std::collections::BTreeMap<String, molten_vcs_core::VcsTreeEntry> =
        base_tree.entries.iter().map(|entry| (entry.path.clone(), entry.clone())).collect();

    let (seen_paths, upserts) = scan_and_stage_workspace_changes(workspace_dir, workspace_dir, &base_by_path, store)?;

    let mut deletes: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for base_path in base_by_path.keys() {
        if !seen_paths.contains(base_path) {
            deletes.insert(base_path.clone());
        }
    }

    let delta = molten_vcs_core::OverlayDelta { upserts, deletes };
    let new_tree: molten_vcs_core::VcsTree = delta.apply_to_tree(&base_tree)?;
    let new_commit = molten_vcs_core::VcsCommit::new(molten_vcs_core::VcsRevisionDraft {
        parents: vec![lease.base_commit.clone()],
        tree_digest: new_tree.digest.clone(),
        author: format!("agent:{}", lease.agent_id),
        timestamp_epoch: now_tick,
        message: commit_msg.to_string(),
        git_oid: None,
    })?;

    let upserts_count = delta.upserts.len();
    let deletes_count = delta.deletes.len();

    // Persist tree, commit, and DAG parentage BEFORE committing FlushWorkspaceOverlay so a crash
    // can never leave `last_flush_commit` pointing at a missing commit object!
    let new_tree_digest = store.put_tree(&new_tree)?;
    let new_commit_digest = store.put_commit(&new_commit)?;
    store.apply_command(molten_vcs_core::VcsCommand::RegisterCommit { commit: new_commit })?;

    store.apply_command(molten_vcs_core::VcsCommand::FlushWorkspaceOverlay {
        workspace_id: workspace_id.to_string(),
        agent_id: lease.agent_id.clone(),
        fence_token: lease.fence_token,
        now_tick,
        delta,
        new_commit: new_commit_digest.clone(),
    })?;

    Ok(FlushWorkspaceReceiptV1 {
        schema: "aspen.vcs.flush-workspace-receipt.v1".to_string(),
        workspace_id: workspace_id.to_string(),
        repo: lease.repo,
        agent_id: lease.agent_id,
        fence_token: lease.fence_token,
        base_commit: lease.base_commit,
        new_commit: new_commit_digest,
        new_tree: new_tree_digest,
        upserts_count,
        deletes_count,
    })
}

/// Expires all active workspace leases whose `expires_at_tick <= now_tick`.
pub fn reap_workspaces(
    now_tick: u64,
    store: &mut crate::store::AspenVcsStore,
) -> Result<ReapWorkspacesReceiptV1, crate::store::VcsStoreError> {
    let receipt = store.apply_command(molten_vcs_core::VcsCommand::ExpireWorkspaceLeases { now_tick })?;
    let expired_workspace_ids = match receipt.outcome {
        molten_vcs_core::VcsApplyOutcome::WorkspaceLeasesExpired { expired_workspace_ids } => expired_workspace_ids,
        other => {
            return Err(crate::store::VcsStoreError::InvalidData {
                context: "ExpireWorkspaceLeases outcome".to_string(),
                message: format!("unexpected outcome: {other:?}"),
            });
        }
    };
    Ok(ReapWorkspacesReceiptV1 {
        schema: "aspen.vcs.reap-workspaces-receipt.v1".to_string(),
        now_tick,
        expired_workspace_ids,
    })
}

fn scan_and_stage_workspace_changes(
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
    let mut seen_paths: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut upserts_vec: Vec<(String, molten_vcs_core::VcsTreeEntry)> = Vec::with_capacity(64);
    let max_blob_bytes = crate::store::MAX_BLOB_BYTES as u64;
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    while let Some((current_dir, depth)) = stack.pop() {
        if depth > crate::store::MAX_TRAVERSAL_DEPTH {
            return Err(crate::store::VcsStoreError::Model(molten_vcs_core::VcsModelError::PayloadTooLarge {
                kind: "workspace_depth".to_string(),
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
            let name_os = entry.file_name();
            let name = name_os.to_string_lossy();
            if name == WORKSPACE_MANIFEST_FILENAME || name == ".git" || name == ".jj" {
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
                if seen_paths.len() >= molten_vcs_core::MAX_TREE_ENTRIES {
                    return Err(crate::store::VcsStoreError::Model(molten_vcs_core::VcsModelError::PayloadTooLarge {
                        kind: "tree_entries".to_string(),
                        actual: seen_paths.len().saturating_add(1),
                        max: molten_vcs_core::MAX_TREE_ENTRIES,
                    }));
                }
                let bytes = crate::store::read_regular_file_bounded(&path, max_blob_bytes, "workspace_file")?;
                let rel = path
                    .strip_prefix(root)
                    .map_err(|err| crate::store::VcsStoreError::InvalidData {
                        context: "strip workspace root".to_string(),
                        message: err.to_string(),
                    })?
                    .to_string_lossy()
                    .replace('\\', "/");
                let digest = molten_vcs_core::VcsDigest::of_bytes(&bytes);
                let size_bytes = bytes.len() as u64;
                let is_unchanged = base_by_path
                    .get(&rel)
                    .is_some_and(|base_entry| base_entry.blob_digest == digest && base_entry.size_bytes == size_bytes);
                if !is_unchanged {
                    let stored = store.put_blob(&bytes)?;
                    let mode = base_by_path.get(&rel).map_or(molten_vcs_core::VcsFileMode::Regular, |e| e.mode);
                    let tree_entry = molten_vcs_core::VcsTreeEntry::new(rel.clone(), stored, mode, size_bytes)?;
                    upserts_vec.push((rel.clone(), tree_entry));
                }
                seen_paths.insert(rel);
            }
        }
        for sub in subdirs.into_iter().rev() {
            stack.push(sub);
        }
    }
    let upserts: std::collections::BTreeMap<String, molten_vcs_core::VcsTreeEntry> = upserts_vec.into_iter().collect();
    Ok((seen_paths, upserts))
}
