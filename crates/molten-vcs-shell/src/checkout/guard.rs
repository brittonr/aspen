use super::*;

pub(super) fn load_and_verify_lease(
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
    debug_assert_eq!(manifest.workspace_id, workspace_id);
    debug_assert_eq!(manifest.base_tree, authoritative_base_tree);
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
    debug_assert!(lease.active);
    debug_assert!(now_tick < lease.expires_at_tick);
    Ok(())
}
