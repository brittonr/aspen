//! Copy-on-write agent workspace materializer backed by Aspen CAS + [`RepositoryStateMachine`].
//!
//! Materializes an immutable `CommitRecord` tree directly from BLAKE3 CAS (zero `git clone` / SSH),
//! tracks modified/added/deleted files as a compact [`molten_vcs_core::OverlayDelta`], flushes only
//! changed blobs back to CAS, and enforces monotonic lease fencing + expiration inside
//! [`RepositoryStateMachine`].

mod model;
mod walk;

pub use model::FlushWorkspaceReceiptV1;
pub use model::FlushWorkspaceRequest;
pub use model::LeaseProvisionRequest;
pub use model::MAX_WORKSPACE_MANIFEST_BYTES;
pub use model::ReapWorkspacesReceiptV1;
pub use model::WORKSPACE_MANIFEST_FILENAME;
pub use model::WorkspaceManifest;

/// Creates a copy-on-write agent workspace for `(repo_name, ref_name)` with an auto-generated
/// deterministic `workspace_id`.
pub fn create_workspace(
    request: &LeaseProvisionRequest<'_>,
    store: &mut crate::store::AspenRepositoryStore,
) -> Result<WorkspaceManifest, crate::store::RepositoryStoreError> {
    let next_seq = store.state().next_fence_token.saturating_add(1);
    let workspace_id = format!("ws-{}-{next_seq}", request.agent_id);
    create_workspace_with_id(&workspace_id, request, store)
}

/// Creates a copy-on-write agent workspace under an explicit `workspace_id`.
pub fn create_workspace_with_id(
    workspace_id: &str,
    request: &LeaseProvisionRequest<'_>,
    store: &mut crate::store::AspenRepositoryStore,
) -> Result<WorkspaceManifest, crate::store::RepositoryStoreError> {
    let LeaseProvisionRequest {
        repo_name,
        ref_name,
        agent_id,
        now_tick,
        lease_ttl_ticks: _,
        dir: workspace_dir,
    } = *request;
    molten_vcs_core::validate_identifier(molten_vcs_core::IdentifierKind("workspace_id"), workspace_id)?;
    molten_vcs_core::validate_repo_name(repo_name)?;
    molten_vcs_core::validate_ref_name(ref_name)?;
    molten_vcs_core::validate_identifier(molten_vcs_core::IdentifierKind("agent_id"), agent_id)?;

    let target = molten_vcs_core::RefKey {
        repo: repo_name,
        ref_name,
    };
    let Some(ref_rec) = store.state().get_ref(target) else {
        return Err(crate::store::RepositoryStoreError::RefNotFound {
            repo: repo_name.to_string(),
            ref_name: ref_name.to_string(),
        });
    };
    let base_commit_digest = ref_rec.commit_digest.clone();
    let base_commit = store.get_commit(&base_commit_digest)?;
    let base_tree_digest = base_commit.tree_digest.clone();

    let (fence_token, expires_at_tick) = acquire_workspace_lease(workspace_id, request, &base_commit_digest, store)?;

    crate::git_bridge::export_commit_tree(target, &base_commit_digest, workspace_dir, store)?;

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
        serde_json::to_vec_pretty(&manifest).map_err(|err| crate::store::RepositoryStoreError::InvalidData {
            context: "encode workspace manifest".to_string(),
            message: err.to_string(),
        })?;
    crate::store::write_verified_file(workspace_dir, WORKSPACE_MANIFEST_FILENAME, &manifest_bytes)?;
    Ok(manifest)
}

/// Scans `workspace_dir` against its base tree, flushes modified/added blobs to CAS as an
/// [`molten_vcs_core::OverlayDelta`], enforces lease validity & fence token in
/// [`RepositoryStateMachine`], and records a new [`molten_vcs_core::CommitRecord`].
pub fn flush_workspace(
    request: &FlushWorkspaceRequest<'_>,
    store: &mut crate::store::AspenRepositoryStore,
) -> Result<FlushWorkspaceReceiptV1, crate::store::RepositoryStoreError> {
    let FlushWorkspaceRequest {
        workspace_id,
        workspace_dir,
        commit_msg,
        now_tick,
    } = *request;
    molten_vcs_core::validate_identifier(molten_vcs_core::IdentifierKind("workspace_id"), workspace_id)?;
    crate::store::reject_if_symlink(workspace_dir)?;

    let (lease, authoritative_base_tree) = load_and_verify_lease(workspace_id, workspace_dir, now_tick, store)?;
    let base_tree = store.get_tree(&authoritative_base_tree)?;
    let base_by_path: std::collections::BTreeMap<String, molten_vcs_core::TreeEntry> =
        base_tree.entries.iter().map(|entry| (entry.path.clone(), entry.clone())).collect();

    let (seen_paths, upserts) =
        walk::scan_and_stage_workspace_changes(workspace_dir, workspace_dir, &base_by_path, store)?;
    let deletes: std::collections::BTreeSet<String> =
        base_by_path.keys().filter(|path| !seen_paths.contains(*path)).cloned().collect();

    let delta = molten_vcs_core::OverlayDelta { upserts, deletes };
    let new_tree = delta.apply_to_tree(&base_tree)?;
    let new_commit = molten_vcs_core::CommitRecord::new(molten_vcs_core::RevisionDraft {
        parents: vec![lease.base_commit.clone()],
        tree_digest: new_tree.digest.clone(),
        author: format!("agent:{}", lease.agent_id),
        timestamp_epoch: now_tick,
        message: commit_msg.to_string(),
        git_oid: None,
    })?;

    let upserts_count = delta.upserts.len();
    let deletes_count = delta.deletes.len();
    let new_tree_digest = store.put_tree(&new_tree)?;
    let new_commit_digest = store.put_commit(&new_commit)?;
    store.apply_command(molten_vcs_core::RepositoryCommand::RegisterCommit { commit: new_commit })?;
    store.apply_command(molten_vcs_core::RepositoryCommand::FlushWorkspaceOverlay {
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

fn acquire_workspace_lease(
    workspace_id: &str,
    request: &LeaseProvisionRequest<'_>,
    base_commit: &molten_vcs_core::ContentDigest,
    store: &mut crate::store::AspenRepositoryStore,
) -> Result<(u64, u64), crate::store::RepositoryStoreError> {
    let receipt = store.apply_command(molten_vcs_core::RepositoryCommand::AcquireWorkspaceLease {
        workspace_id: workspace_id.to_string(),
        repo: request.repo_name.to_string(),
        base_ref: request.ref_name.to_string(),
        base_commit: base_commit.clone(),
        agent_id: request.agent_id.to_string(),
        now_tick: request.now_tick,
        lease_ttl_ticks: request.lease_ttl_ticks,
    })?;
    match receipt.outcome {
        molten_vcs_core::ApplyOutcome::WorkspaceLeaseAcquired {
            fence_token,
            expires_at_tick,
            ..
        } => Ok((fence_token, expires_at_tick)),
        other => Err(crate::store::RepositoryStoreError::InvalidData {
            context: "AcquireWorkspaceLease outcome".to_string(),
            message: format!("unexpected outcome: {other:?}"),
        }),
    }
}

fn load_and_verify_lease(
    workspace_id: &str,
    workspace_dir: &std::path::Path,
    now_tick: u64,
    store: &crate::store::AspenRepositoryStore,
) -> Result<(molten_vcs_core::VirtualWorkspaceLease, molten_vcs_core::ContentDigest), crate::store::RepositoryStoreError>
{
    let manifest_path = workspace_dir.join(WORKSPACE_MANIFEST_FILENAME);
    let manifest_bytes = crate::store::read_regular_file_bounded(
        &manifest_path,
        MAX_WORKSPACE_MANIFEST_BYTES as u64,
        "workspace_manifest",
    )?;
    let manifest: WorkspaceManifest =
        serde_json::from_slice(&manifest_bytes).map_err(|err| crate::store::RepositoryStoreError::InvalidData {
            context: "decode workspace manifest".to_string(),
            message: err.to_string(),
        })?;
    if manifest.workspace_id != workspace_id {
        return Err(crate::store::RepositoryStoreError::InvalidData {
            context: "workspace manifest check".to_string(),
            message: format!("manifest workspace_id `{}` != authoritative `{workspace_id}`", manifest.workspace_id),
        });
    }

    let lease = store
        .state()
        .workspaces
        .get(workspace_id)
        .ok_or_else(|| {
            crate::store::RepositoryStoreError::State(molten_vcs_core::StateError::WorkspaceNotFound {
                workspace_id: workspace_id.to_string(),
            })
        })?
        .clone();
    verify_lease_against_manifest(workspace_id, &lease, &manifest, now_tick)?;
    let authoritative_base_tree = store.get_commit(&lease.base_commit)?.tree_digest;
    if manifest.base_tree != authoritative_base_tree {
        return Err(crate::store::RepositoryStoreError::InvalidData {
            context: "workspace manifest check".to_string(),
            message: format!(
                "manifest base_tree `{}` != authoritative `{authoritative_base_tree}`",
                manifest.base_tree
            ),
        });
    }
    Ok((lease, authoritative_base_tree))
}

fn verify_lease_against_manifest(
    workspace_id: &str,
    lease: &molten_vcs_core::VirtualWorkspaceLease,
    manifest: &WorkspaceManifest,
    now_tick: u64,
) -> Result<(), crate::store::RepositoryStoreError> {
    if !lease.active {
        return Err(crate::store::RepositoryStoreError::State(molten_vcs_core::StateError::WorkspaceInactive {
            workspace_id: workspace_id.to_string(),
        }));
    }
    if lease.agent_id != manifest.agent_id {
        return Err(crate::store::RepositoryStoreError::State(molten_vcs_core::StateError::WorkspaceOwnerMismatch {
            workspace_id: workspace_id.to_string(),
            expected_agent: lease.agent_id.clone(),
            actual_agent: manifest.agent_id.clone(),
        }));
    }
    if lease.fence_token != manifest.fence_token {
        return Err(crate::store::RepositoryStoreError::State(molten_vcs_core::StateError::StaleFenceToken {
            workspace_id: workspace_id.to_string(),
            expected: lease.fence_token,
            actual: manifest.fence_token,
        }));
    }
    if now_tick >= lease.expires_at_tick {
        return Err(crate::store::RepositoryStoreError::State(molten_vcs_core::StateError::WorkspaceLeaseExpired {
            workspace_id: workspace_id.to_string(),
            expires_at_tick: lease.expires_at_tick,
            now_tick,
        }));
    }
    if manifest.repo != lease.repo {
        return Err(crate::store::RepositoryStoreError::InvalidData {
            context: "workspace manifest check".to_string(),
            message: format!("manifest repo `{}` != authoritative `{}`", manifest.repo, lease.repo),
        });
    }
    if manifest.base_commit != lease.base_commit {
        return Err(crate::store::RepositoryStoreError::InvalidData {
            context: "workspace manifest check".to_string(),
            message: format!(
                "manifest base_commit `{}` != authoritative `{}`",
                manifest.base_commit, lease.base_commit
            ),
        });
    }
    Ok(())
}

/// Expires all active workspace leases whose `expires_at_tick <= now_tick`.
pub fn reap_workspaces(
    now_tick: u64,
    store: &mut crate::store::AspenRepositoryStore,
) -> Result<ReapWorkspacesReceiptV1, crate::store::RepositoryStoreError> {
    let receipt = store.apply_command(molten_vcs_core::RepositoryCommand::ExpireWorkspaceLeases { now_tick })?;
    let expired_workspace_ids = match receipt.outcome {
        molten_vcs_core::ApplyOutcome::WorkspaceLeasesExpired { expired_workspace_ids } => expired_workspace_ids,
        other => {
            return Err(crate::store::RepositoryStoreError::InvalidData {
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
