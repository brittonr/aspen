//! Copy-on-write agent workspace materializer backed by Aspen CAS + [`VcsStateMachine`].
//!
//! Materializes an immutable `VcsCommit` tree directly from BLAKE3 CAS (zero `git clone` / SSH),
//! tracks modified/added/deleted files as a compact [`OverlayDelta`], flushes only changed blobs
//! back to CAS, and enforces monotonic lease fencing + expiration inside [`VcsStateMachine`].

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use molten_vcs_core::OverlayDelta;
use molten_vcs_core::VcsApplyOutcome;
use molten_vcs_core::VcsCommand;
use molten_vcs_core::VcsCommit;
use molten_vcs_core::VcsDigest;
use molten_vcs_core::VcsFileMode;
use molten_vcs_core::VcsTree;
use molten_vcs_core::VcsTreeEntry;
use molten_vcs_core::validate_identifier;
use molten_vcs_core::validate_ref_name;
use molten_vcs_core::validate_repo_name;
use serde::Deserialize;
use serde::Serialize;

use crate::git_bridge::export_commit_tree;
use crate::store::AspenVcsStore;
use crate::store::VcsStoreError;
use crate::store::reject_if_symlink;
use crate::store::write_verified_file;

/// Manifest file written inside materialized workspaces (excluded from overlay scans).
pub const WORKSPACE_MANIFEST_FILENAME: &str = ".aspen-workspace.json";

/// Durable manifest recorded inside a materialized agent workspace.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct WorkspaceManifest {
    pub schema: String,
    pub workspace_id: String,
    pub repo: String,
    pub base_ref: String,
    pub base_commit: VcsDigest,
    pub base_tree: VcsDigest,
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
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct FlushWorkspaceReceiptV1 {
    pub schema: String,
    pub workspace_id: String,
    pub repo: String,
    pub agent_id: String,
    pub fence_token: u64,
    pub base_commit: VcsDigest,
    pub new_commit: VcsDigest,
    pub new_tree: VcsDigest,
    pub upserts_count: usize,
    pub deletes_count: usize,
}

/// Receipt emitted by [`reap_workspaces`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct ReapWorkspacesReceiptV1 {
    pub schema: String,
    pub now_tick: u64,
    pub expired_workspace_ids: Vec<String>,
}

/// Creates a copy-on-write agent workspace for `(repo_name, ref_name)` with an auto-generated
/// deterministic `workspace_id`.
pub fn create_workspace(
    repo_name: &str,
    ref_name: &str,
    agent_id: &str,
    now_tick: u64,
    lease_ttl_ticks: u64,
    workspace_dir: &Path,
    store: &mut AspenVcsStore,
) -> Result<WorkspaceManifest, VcsStoreError> {
    let next_seq = store.state().next_fence_token.saturating_add(1);
    let workspace_id = format!("ws-{agent_id}-{next_seq}");
    create_workspace_with_id(
        &workspace_id,
        repo_name,
        ref_name,
        agent_id,
        now_tick,
        lease_ttl_ticks,
        workspace_dir,
        store,
    )
}

/// Creates a copy-on-write agent workspace under an explicit `workspace_id`.
pub fn create_workspace_with_id(
    workspace_id: &str,
    repo_name: &str,
    ref_name: &str,
    agent_id: &str,
    now_tick: u64,
    lease_ttl_ticks: u64,
    workspace_dir: &Path,
    store: &mut AspenVcsStore,
) -> Result<WorkspaceManifest, VcsStoreError> {
    validate_identifier("workspace_id", workspace_id)?;
    validate_repo_name(repo_name)?;
    validate_ref_name(ref_name)?;
    validate_identifier("agent_id", agent_id)?;

    let Some(ref_rec) = store.state().get_ref(repo_name, ref_name) else {
        return Err(VcsStoreError::RefNotFound {
            repo: repo_name.to_string(),
            ref_name: ref_name.to_string(),
        });
    };
    let base_commit_digest = ref_rec.commit_digest.clone();
    let base_commit = store.get_commit(&base_commit_digest)?;
    let base_tree_digest = base_commit.tree_digest.clone();

    let receipt = store.apply_command(VcsCommand::AcquireWorkspaceLease {
        workspace_id: workspace_id.to_string(),
        repo: repo_name.to_string(),
        base_ref: ref_name.to_string(),
        base_commit: base_commit_digest.clone(),
        agent_id: agent_id.to_string(),
        now_tick,
        lease_ttl_ticks,
    })?;
    let (fence_token, expires_at_tick) = match receipt.outcome {
        VcsApplyOutcome::WorkspaceLeaseAcquired {
            fence_token,
            expires_at_tick,
            ..
        } => (fence_token, expires_at_tick),
        other => {
            return Err(VcsStoreError::InvalidData {
                context: "AcquireWorkspaceLease outcome".to_string(),
                message: format!("unexpected outcome: {other:?}"),
            });
        }
    };

    export_commit_tree(repo_name, ref_name, &base_commit_digest, workspace_dir, store)?;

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
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(|err| VcsStoreError::InvalidData {
        context: "encode workspace manifest".to_string(),
        message: err.to_string(),
    })?;
    write_verified_file(workspace_dir, WORKSPACE_MANIFEST_FILENAME, &manifest_bytes)?;
    Ok(manifest)
}

/// Scans `workspace_dir` against its base tree, flushes modified/added blobs to CAS as an
/// [`OverlayDelta`], enforces lease validity & fence token in [`VcsStateMachine`], and records a
/// new [`VcsCommit`].
pub fn flush_workspace(
    workspace_id: &str,
    workspace_dir: &Path,
    commit_msg: &str,
    now_tick: u64,
    store: &mut AspenVcsStore,
) -> Result<FlushWorkspaceReceiptV1, VcsStoreError> {
    validate_identifier("workspace_id", workspace_id)?;
    reject_if_symlink(workspace_dir)?;

    let manifest_path = workspace_dir.join(WORKSPACE_MANIFEST_FILENAME);
    reject_if_symlink(&manifest_path)?;
    let manifest_bytes = fs::read(&manifest_path).map_err(|err| VcsStoreError::Io {
        context: format!("read workspace manifest {}", manifest_path.display()),
        message: err.to_string(),
    })?;
    let manifest: WorkspaceManifest =
        serde_json::from_slice(&manifest_bytes).map_err(|err| VcsStoreError::InvalidData {
            context: "decode workspace manifest".to_string(),
            message: err.to_string(),
        })?;
    if manifest.workspace_id != workspace_id {
        return Err(VcsStoreError::InvalidData {
            context: "workspace manifest check".to_string(),
            message: format!("manifest workspace_id `{}` != requested `{workspace_id}`", manifest.workspace_id),
        });
    }

    let base_tree = store.get_tree(&manifest.base_tree)?;
    let mut base_by_path: BTreeMap<String, VcsTreeEntry> = BTreeMap::new();
    for entry in &base_tree.entries {
        base_by_path.insert(entry.path.clone(), entry.clone());
    }

    let mut current_files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    scan_workspace_files(workspace_dir, workspace_dir, &mut current_files)?;

    let mut upserts: BTreeMap<String, VcsTreeEntry> = BTreeMap::new();
    let mut deletes: BTreeSet<String> = BTreeSet::new();

    for (rel_path, bytes) in &current_files {
        let digest = VcsDigest::of_bytes(bytes);
        let size_bytes = bytes.len() as u64;
        let unchanged = base_by_path
            .get(rel_path)
            .is_some_and(|base_entry| base_entry.blob_digest == digest && base_entry.size_bytes == size_bytes);
        if !unchanged {
            let stored = store.put_blob(bytes)?;
            let mode = base_by_path.get(rel_path).map_or(VcsFileMode::Regular, |e| e.mode);
            let entry = VcsTreeEntry::new(rel_path.clone(), stored, mode, size_bytes)?;
            upserts.insert(rel_path.clone(), entry);
        }
    }

    for base_path in base_by_path.keys() {
        if !current_files.contains_key(base_path) {
            deletes.insert(base_path.clone());
        }
    }

    let delta = OverlayDelta { upserts, deletes };
    let new_tree: VcsTree = delta.apply_to_tree(&base_tree)?;
    let new_commit = VcsCommit::new(
        vec![manifest.base_commit.clone()],
        new_tree.digest.clone(),
        format!("agent:{}", manifest.agent_id),
        now_tick,
        commit_msg.to_string(),
        None,
    )?;

    let upserts_count = delta.upserts.len();
    let deletes_count = delta.deletes.len();

    // Enforce lease active + agent ownership + fence token + expiry BEFORE publishing commit!
    store.apply_command(VcsCommand::FlushWorkspaceOverlay {
        workspace_id: workspace_id.to_string(),
        agent_id: manifest.agent_id.clone(),
        fence_token: manifest.fence_token,
        now_tick,
        delta,
        new_commit: new_commit.commit_digest.clone(),
    })?;

    let new_tree_digest = store.put_tree(&new_tree)?;
    let new_commit_digest = store.put_commit(&new_commit)?;
    store.apply_command(VcsCommand::RegisterCommit { commit: new_commit })?;

    Ok(FlushWorkspaceReceiptV1 {
        schema: "aspen.vcs.flush-workspace-receipt.v1".to_string(),
        workspace_id: workspace_id.to_string(),
        repo: manifest.repo,
        agent_id: manifest.agent_id,
        fence_token: manifest.fence_token,
        base_commit: manifest.base_commit,
        new_commit: new_commit_digest,
        new_tree: new_tree_digest,
        upserts_count,
        deletes_count,
    })
}

/// Expires all active workspace leases whose `expires_at_tick <= now_tick`.
pub fn reap_workspaces(now_tick: u64, store: &mut AspenVcsStore) -> Result<ReapWorkspacesReceiptV1, VcsStoreError> {
    let receipt = store.apply_command(VcsCommand::ExpireWorkspaceLeases { now_tick })?;
    let expired_workspace_ids = match receipt.outcome {
        VcsApplyOutcome::WorkspaceLeasesExpired { expired_workspace_ids } => expired_workspace_ids,
        other => {
            return Err(VcsStoreError::InvalidData {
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

fn scan_workspace_files(dir: &Path, root: &Path, out: &mut BTreeMap<String, Vec<u8>>) -> Result<(), VcsStoreError> {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current_dir) = stack.pop() {
        let mut entries: Vec<_> = fs::read_dir(&current_dir)
            .map_err(|err| VcsStoreError::Io {
                context: format!("read_dir {}", current_dir.display()),
                message: err.to_string(),
            })?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|err| VcsStoreError::Io {
                context: format!("read_dir entry {}", current_dir.display()),
                message: err.to_string(),
            })?;
        entries.sort_by_key(fs::DirEntry::file_name);

        let mut subdirs = Vec::new();
        for entry in entries {
            let name_os = entry.file_name();
            let name = name_os.to_string_lossy();
            if name == WORKSPACE_MANIFEST_FILENAME || name == ".git" || name == ".jj" {
                continue;
            }
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).map_err(|err| VcsStoreError::Io {
                context: format!("symlink_metadata {}", path.display()),
                message: err.to_string(),
            })?;
            if meta.file_type().is_symlink() {
                return Err(VcsStoreError::SymlinkRejected {
                    path: path.display().to_string(),
                });
            }
            if meta.file_type().is_dir() {
                subdirs.push(path);
            } else if meta.file_type().is_file() {
                let bytes = fs::read(&path).map_err(|err| VcsStoreError::Io {
                    context: format!("read workspace file {}", path.display()),
                    message: err.to_string(),
                })?;
                let rel = path
                    .strip_prefix(root)
                    .map_err(|err| VcsStoreError::InvalidData {
                        context: "strip workspace root".to_string(),
                        message: err.to_string(),
                    })?
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, bytes);
            }
        }
        for sub in subdirs.into_iter().rev() {
            stack.push(sub);
        }
    }
    Ok(())
}
