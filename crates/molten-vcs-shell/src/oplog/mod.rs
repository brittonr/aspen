//! Jujutsu (`jj`) shared operation-log and working-copy sync bridge backed by Aspen CAS +
//! [`RepositoryStateMachine`].
//!
//! Captures `.jj/repo/op_store` / `.jj/repo/op_heads` metadata and the current working-copy file
//! tree into content-addressed BLAKE3 blobs and appends an immutable `AppendJjOp` entry without
//! syncing `.git/` over Syncthing.

mod walk;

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
    pub op_id: molten_vcs_core::ContentDigest,
    pub parent_ops: Vec<molten_vcs_core::ContentDigest>,
    pub view_digest: molten_vcs_core::ContentDigest,
    pub working_copy_commit: molten_vcs_core::ContentDigest,
    pub working_copy_tree: molten_vcs_core::ContentDigest,
    pub op_store_blobs_captured: u64,
    pub working_copy_files_captured: u64,
    pub op_heads: std::collections::BTreeSet<molten_vcs_core::ContentDigest>,
}

/// Parameters for [`sync_jj_repo`].
#[derive(Clone, Copy, Debug)]
pub struct JjSyncRequest<'a> {
    pub repo_name: &'a str,
    pub repo_dir: &'a std::path::Path,
    pub origin_node: &'a str,
    pub timestamp_epoch: u64,
}

/// Captures a repository's `.jj/repo/{op_store,op_heads}` state and working-copy tree into Aspen
/// CAS + `AppendJjOp`, returning a deterministic [`JjSyncReceiptV1`].
pub fn sync_jj_repo(
    request: &JjSyncRequest<'_>,
    store: &mut crate::store::AspenRepositoryStore,
) -> Result<JjSyncReceiptV1, crate::store::RepositoryStoreError> {
    let JjSyncRequest {
        repo_name,
        repo_dir,
        origin_node,
        timestamp_epoch,
    } = *request;
    molten_vcs_core::validate_repo_name(repo_name)?;
    molten_vcs_core::validate_identifier(molten_vcs_core::IdentifierKind("origin_node"), origin_node)?;
    crate::store::reject_if_symlink(repo_dir)?;

    let (op_store_entries, op_store_blobs_captured) = capture_jj_op_store(repo_dir, store)?;
    let (wc_entries, mut registered_digests) = walk::scan_working_tree(repo_dir, repo_dir, store)?;
    let working_copy_files_captured = wc_entries.len() as u64;
    let wc_tree = molten_vcs_core::TreeSnapshot::from_entries(wc_entries)?;
    let wc_tree_digest = store.put_tree(&wc_tree)?;

    let parent_ops: Vec<molten_vcs_core::ContentDigest> = store.state().jj_op_heads(repo_name).into_iter().collect();
    let parent_commits = collect_parent_commits(store, repo_name, &parent_ops);
    let wc_commit = molten_vcs_core::CommitRecord::new(molten_vcs_core::RevisionDraft {
        parents: parent_commits,
        tree_digest: wc_tree_digest.clone(),
        author: format!("jj-sync@{origin_node}"),
        timestamp_epoch,
        message: format!("jj working copy snapshot from {origin_node}"),
        git_oid: None,
    })?;
    let wc_commit_digest = store.put_commit(&wc_commit)?;

    let (view_digest, op_store_digests) = compute_view_digest(&wc_tree_digest, &op_store_entries)?;
    registered_digests.extend(op_store_digests);
    let op_id = compute_op_id(OpOrigin { repo_name, origin_node }, &view_digest, (&wc_commit_digest, &parent_ops));

    if !registered_digests.is_empty() {
        store.apply_command(molten_vcs_core::RepositoryCommand::RegisterObjects {
            digests: registered_digests,
        })?;
    }
    store.apply_command(molten_vcs_core::RepositoryCommand::RegisterCommit { commit: wc_commit })?;
    store.apply_command(molten_vcs_core::RepositoryCommand::AppendJjOp {
        repo: repo_name.to_string(),
        op_id: op_id.clone(),
        parent_ops: parent_ops.clone(),
        view_digest: view_digest.clone(),
        working_copy_commit: wc_commit_digest.clone(),
        origin_node: origin_node.to_string(),
    })?;

    let op_heads = store.state().jj_op_heads(repo_name);
    debug_assert!(!op_heads.is_empty());
    debug_assert!(!op_id.as_str().is_empty());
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
    op_id: &molten_vcs_core::ContentDigest,
    target_dir: &std::path::Path,
    store: &crate::store::AspenRepositoryStore,
) -> Result<crate::git_bridge::ExportTreeReceiptV1, crate::store::RepositoryStoreError> {
    let Some(op) = store.state().jj_ops.get(repo_name).and_then(|log| log.operations.get(op_id)) else {
        return Err(crate::store::RepositoryStoreError::ObjectNotFound {
            object_kind: "jj_op",
            digest: op_id.to_string(),
        });
    };
    let pseudo_ref = format!("refs/jj/ops/{}", op_id.as_str());
    crate::git_bridge::export_commit_tree(
        molten_vcs_core::RefKey {
            repo: repo_name,
            ref_name: &pseudo_ref,
        },
        &op.working_copy_commit,
        target_dir,
        store,
    )
}

fn capture_jj_op_store(
    repo_dir: &std::path::Path,
    store: &crate::store::AspenRepositoryStore,
) -> Result<(Vec<(String, molten_vcs_core::ContentDigest)>, u64), crate::store::RepositoryStoreError> {
    let mut op_store_entries: Vec<(String, molten_vcs_core::ContentDigest)> = Vec::new();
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
                    let batch = walk::capture_dir_blobs(&sub, &jj_repo_dir, op_store_entries.len(), store)?;
                    op_store_blobs_captured = op_store_blobs_captured.saturating_add(batch.len() as u64);
                    op_store_entries.extend(batch);
                }
            }
        }
    }
    op_store_entries.sort_by(|a, b| a.0.cmp(&b.0));
    debug_assert_eq!(u64::try_from(op_store_entries.len()).ok(), Some(op_store_blobs_captured));
    debug_assert!(op_store_entries.windows(2).all(|pair| pair[0].0 <= pair[1].0));
    Ok((op_store_entries, op_store_blobs_captured))
}

fn collect_parent_commits(
    store: &crate::store::AspenRepositoryStore,
    repo_name: &str,
    parent_ops: &[molten_vcs_core::ContentDigest],
) -> Vec<molten_vcs_core::ContentDigest> {
    parent_ops
        .iter()
        .filter_map(|op_id| {
            store
                .state()
                .jj_ops
                .get(repo_name)
                .and_then(|log| log.operations.get(op_id))
                .map(|op| op.working_copy_commit.clone())
        })
        .collect()
}

fn compute_view_digest(
    wc_tree_digest: &molten_vcs_core::ContentDigest,
    op_store_entries: &[(String, molten_vcs_core::ContentDigest)],
) -> Result<(molten_vcs_core::ContentDigest, Vec<molten_vcs_core::ContentDigest>), crate::store::RepositoryStoreError> {
    let mut view_hasher = blake3::Hasher::new();
    let mut digests = Vec::with_capacity(op_store_entries.len());
    view_hasher.update(JJ_VIEW_DOMAIN);
    view_hasher.update(wc_tree_digest.as_str().as_bytes());
    view_hasher.update(&(op_store_entries.len() as u64).to_le_bytes());
    for (rel, digest) in op_store_entries {
        view_hasher.update(&(rel.len() as u64).to_le_bytes());
        view_hasher.update(rel.as_bytes());
        view_hasher.update(digest.as_str().as_bytes());
        digests.push(digest.clone());
    }
    Ok((molten_vcs_core::ContentDigest::parse(view_hasher.finalize().to_hex().as_str())?, digests))
}

struct OpOrigin<'a> {
    repo_name: &'a str,
    origin_node: &'a str,
}

fn compute_op_id(
    origin: OpOrigin<'_>,
    view_digest: &molten_vcs_core::ContentDigest,
    commit_and_parents: (&molten_vcs_core::ContentDigest, &[molten_vcs_core::ContentDigest]),
) -> molten_vcs_core::ContentDigest {
    let (wc_commit_digest, parent_ops) = commit_and_parents;
    let mut op_parts: Vec<&[u8]> = Vec::with_capacity(usize::saturating_add(4, parent_ops.len()));
    op_parts.push(origin.repo_name.as_bytes());
    op_parts.push(origin.origin_node.as_bytes());
    op_parts.push(view_digest.as_str().as_bytes());
    op_parts.push(wc_commit_digest.as_str().as_bytes());
    for parent in parent_ops {
        op_parts.push(parent.as_str().as_bytes());
    }
    molten_vcs_core::ContentDigest::of_domain_parts(JJ_OP_DOMAIN, &op_parts)
}
