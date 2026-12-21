//! Safe bidirectional Git and Radicle COB mirror bridge for Aspen VCS storage.
//!
//! Invokes `git` directly via `std::process::Command` with zero shell interpolation, bounded
//! stdout/stderr reads, validated Git OIDs, and strict BLAKE3 integrity verification on both
//! import and tree export.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;

use molten_vcs_core::ProofCarryingMergeBundle;
use molten_vcs_core::VcsCommand;
use molten_vcs_core::VcsCommit;
use molten_vcs_core::VcsDigest;
use molten_vcs_core::VcsFileMode;
use molten_vcs_core::VcsTree;
use molten_vcs_core::VcsTreeEntry;
use molten_vcs_core::validate_git_oid;
use molten_vcs_core::validate_ref_name;
use molten_vcs_core::validate_repo_name;
use serde::Deserialize;
use serde::Serialize;

use crate::store::AspenVcsStore;
use crate::store::MAX_BLOB_BYTES;
use crate::store::VcsStoreError;
use crate::store::ensure_dir_no_symlink;
use crate::store::reject_if_symlink;
use crate::store::write_verified_file;

const MIGRATION_RECEIPT_DOMAIN: &[u8] = b"aspen.vcs.migration-receipt.v1\0";
const FLEET_RECEIPT_DOMAIN: &[u8] = b"aspen.vcs.fleet-migration-receipt.v1\0";
const MAX_GIT_META_BYTES: usize = 16 * 1024 * 1024;
const MAX_STDERR_BYTES: usize = 64 * 1024;

/// Canonical receipt emitted by [`import_git_repo`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct MigrationReceiptV1 {
    pub schema: String,
    pub repo: String,
    pub commits_imported: u64,
    pub trees_imported: u64,
    pub blobs_imported: u64,
    pub refs_imported: u64,
    pub cobs_imported: u64,
    pub state_digest: VcsDigest,
    pub receipt_digest: VcsDigest,
}

impl MigrationReceiptV1 {
    fn build(
        repo: String,
        commits_imported: u64,
        trees_imported: u64,
        blobs_imported: u64,
        refs_imported: u64,
        cobs_imported: u64,
        state_digest: VcsDigest,
    ) -> Self {
        let receipt_digest = VcsDigest::of_domain_parts(MIGRATION_RECEIPT_DOMAIN, &[
            repo.as_bytes(),
            &commits_imported.to_le_bytes(),
            &trees_imported.to_le_bytes(),
            &blobs_imported.to_le_bytes(),
            &refs_imported.to_le_bytes(),
            &cobs_imported.to_le_bytes(),
            state_digest.as_str().as_bytes(),
        ]);
        Self {
            schema: "aspen.vcs.migration-receipt.v1".to_string(),
            repo,
            commits_imported,
            trees_imported,
            blobs_imported,
            refs_imported,
            cobs_imported,
            state_digest,
            receipt_digest,
        }
    }
}

/// Canonical receipt emitted by batch fleet migration (`aspen-vcs migrate-fleet`).
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct FleetMigrationReceiptV1 {
    pub schema: String,
    pub repos: Vec<MigrationReceiptV1>,
    pub total_commits: u64,
    pub total_blobs: u64,
    pub total_refs: u64,
    pub total_cobs: u64,
    pub final_state_digest: VcsDigest,
    pub receipt_digest: VcsDigest,
}

/// Receipt returned by [`export_git_ref`] and [`export_commit_tree`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct ExportTreeReceiptV1 {
    pub schema: String,
    pub repo: String,
    pub ref_name: String,
    pub commit_digest: VcsDigest,
    pub tree_digest: VcsDigest,
    pub files_exported: u64,
    pub bytes_exported: u64,
}

/// Imports refs (`refs/heads/*`, `refs/tags/*`), reachable commits, trees, blobs, and Radicle COB
/// refs (`refs/namespaces/*/refs/cobs/*`) from a Git repository into Aspen CAS + `VcsStateMachine`.
pub fn import_git_repo(
    repo_name: &str,
    git_dir: &Path,
    store: &mut AspenVcsStore,
) -> Result<MigrationReceiptV1, VcsStoreError> {
    import_git_repo_with_proof(repo_name, git_dir, None, store)
}

/// Imports a Git repository, optionally supplying a [`ProofCarryingMergeBundle`] for advancing
/// already-existing protected branches.
pub fn import_git_repo_with_proof(
    repo_name: &str,
    git_dir: &Path,
    proof_bundle: Option<ProofCarryingMergeBundle>,
    store: &mut AspenVcsStore,
) -> Result<MigrationReceiptV1, VcsStoreError> {
    validate_repo_name(repo_name)?;
    let resolved_git_dir = resolve_git_dir(git_dir)?;

    let refs_raw = run_git(
        &resolved_git_dir,
        &[
            "for-each-ref",
            "--format=%(refname)%00%(objecttype)%00%(objectname)",
            "--",
            "refs/heads",
            "refs/tags",
            "refs/namespaces",
        ],
        MAX_GIT_META_BYTES,
    )?;

    let mut standard_refs: Vec<(String, String, String)> = Vec::new();
    let mut cob_refs: Vec<(String, String, String)> = Vec::new();

    for line in refs_raw.split(|b| *b == b'\n') {
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split(|b| *b == 0);
        let (Some(ref_b), Some(type_b), Some(oid_b)) = (parts.next(), parts.next(), parts.next()) else {
            return Err(VcsStoreError::InvalidData {
                context: "git for-each-ref".to_string(),
                message: "malformed for-each-ref record".to_string(),
            });
        };
        let ref_name = String::from_utf8(ref_b.to_vec()).map_err(|err| VcsStoreError::InvalidData {
            context: "git ref name utf8".to_string(),
            message: err.to_string(),
        })?;
        let obj_type = String::from_utf8(type_b.to_vec()).map_err(|err| VcsStoreError::InvalidData {
            context: "git object type utf8".to_string(),
            message: err.to_string(),
        })?;
        let git_oid = String::from_utf8(oid_b.to_vec()).map_err(|err| VcsStoreError::InvalidData {
            context: "git oid utf8".to_string(),
            message: err.to_string(),
        })?;
        validate_ref_name(&ref_name)?;
        validate_git_oid(&git_oid)?;

        if parse_radicle_cob_ref(&ref_name).is_some() {
            cob_refs.push((ref_name, obj_type, git_oid));
        } else if ref_name.starts_with("refs/heads/") || ref_name.starts_with("refs/tags/") {
            standard_refs.push((ref_name, obj_type, git_oid));
        }
    }

    let mut commits_imported = 0u64;
    let mut trees_imported = 0u64;
    let mut blobs_imported = 0u64;
    let mut refs_imported = 0u64;
    let mut cobs_imported = 0u64;
    let mut seen_blobs: BTreeSet<VcsDigest> = BTreeSet::new();
    let mut seen_trees: BTreeSet<VcsDigest> = BTreeSet::new();

    for (ref_name, obj_type, raw_oid) in standard_refs {
        let target_commit_oid = if obj_type == "commit" {
            raw_oid
        } else if obj_type == "tag" {
            peel_tag_to_commit(&resolved_git_dir, &raw_oid)?
        } else {
            continue;
        };

        let rev_list_raw = run_git(
            &resolved_git_dir,
            &["rev-list", "--reverse", "--topo-order", &target_commit_oid],
            MAX_GIT_META_BYTES,
        )?;
        let rev_list_str = String::from_utf8(rev_list_raw).map_err(|err| VcsStoreError::InvalidData {
            context: "git rev-list utf8".to_string(),
            message: err.to_string(),
        })?;

        for commit_oid in rev_list_str.lines().filter(|l| !l.is_empty()) {
            validate_git_oid(commit_oid)?;
            if store.lookup_aspen_by_git(repo_name, commit_oid)?.is_some() {
                continue;
            }
            let imported = import_single_commit(
                repo_name,
                &resolved_git_dir,
                commit_oid,
                &mut seen_blobs,
                &mut seen_trees,
                store,
            )?;
            commits_imported = commits_imported.saturating_add(1);
            trees_imported = trees_imported.saturating_add(imported.trees_added);
            blobs_imported = blobs_imported.saturating_add(imported.blobs_added);
        }

        let Some(head_digest) = store.lookup_aspen_by_git(repo_name, &target_commit_oid)? else {
            return Err(VcsStoreError::InvalidData {
                context: "resolve imported head commit".to_string(),
                message: format!("commit {target_commit_oid} missing after import"),
            });
        };

        let existing = store.state().get_ref(repo_name, &ref_name).map(|r| r.commit_digest.clone());
        match existing {
            None => {
                store.apply_command(VcsCommand::BootstrapImportRef {
                    repo: repo_name.to_string(),
                    ref_name: ref_name.clone(),
                    commit_digest: head_digest,
                    git_oid: target_commit_oid,
                })?;
                refs_imported = refs_imported.saturating_add(1);
            }
            Some(old) if old == head_digest => {}
            Some(old) => {
                let touched_paths = compute_touched_paths(store, &old, &head_digest)?;
                store.apply_command(VcsCommand::AdvanceRef {
                    repo: repo_name.to_string(),
                    ref_name: ref_name.clone(),
                    expected_old: Some(old),
                    new_commit: head_digest,
                    proof_bundle: proof_bundle.clone(),
                    allow_force: false,
                    touched_paths,
                })?;
                refs_imported = refs_imported.saturating_add(1);
            }
        }
    }

    for (ref_name, obj_type, git_oid) in cob_refs {
        let Some((actor_id, cob_type, object_id)) = parse_radicle_cob_ref(&ref_name) else {
            continue;
        };
        let payload_json = extract_cob_payload_json(
            &resolved_git_dir,
            &obj_type,
            &git_oid,
            &actor_id,
            &mut seen_blobs,
            &mut blobs_imported,
            store,
        )?;
        let payload_digest = VcsDigest::of_bytes(payload_json.as_bytes());
        let current = store.state().get_cob(repo_name, &cob_type, &object_id);
        if let Some(existing) = current
            && existing.payload_digest == payload_digest
        {
            continue;
        }
        let expected_epoch = current.map_or(0, |c| c.epoch);
        store.apply_command(VcsCommand::UpsertCob {
            repo: repo_name.to_string(),
            cob_type,
            object_id,
            actor_id,
            expected_epoch,
            payload_digest,
            payload_json,
        })?;
        cobs_imported = cobs_imported.saturating_add(1);
    }

    let state_digest = store.state().state_digest();
    Ok(MigrationReceiptV1::build(
        repo_name.to_string(),
        commits_imported,
        trees_imported,
        blobs_imported,
        refs_imported,
        cobs_imported,
        state_digest,
    ))
}

/// Batch imports multiple `(repo_name, git_dir)` repositories and emits
/// [`FleetMigrationReceiptV1`].
pub fn migrate_fleet(
    repos: &[(String, PathBuf)],
    store: &mut AspenVcsStore,
) -> Result<FleetMigrationReceiptV1, VcsStoreError> {
    let mut receipts = Vec::with_capacity(repos.len());
    let mut total_commits = 0u64;
    let mut total_blobs = 0u64;
    let mut total_refs = 0u64;
    let mut total_cobs = 0u64;

    for (repo_name, git_dir) in repos {
        let receipt = import_git_repo(repo_name, git_dir, store)?;
        total_commits = total_commits.saturating_add(receipt.commits_imported);
        total_blobs = total_blobs.saturating_add(receipt.blobs_imported);
        total_refs = total_refs.saturating_add(receipt.refs_imported);
        total_cobs = total_cobs.saturating_add(receipt.cobs_imported);
        receipts.push(receipt);
    }

    let final_state_digest = store.state().state_digest();
    let mut hasher = blake3::Hasher::new();
    hasher.update(FLEET_RECEIPT_DOMAIN);
    hasher.update(&(receipts.len() as u64).to_le_bytes());
    for receipt in &receipts {
        hasher.update(receipt.receipt_digest.as_str().as_bytes());
    }
    hasher.update(final_state_digest.as_str().as_bytes());
    let receipt_digest = VcsDigest::parse(hasher.finalize().to_hex().as_str())?;

    Ok(FleetMigrationReceiptV1 {
        schema: "aspen.vcs.fleet-migration-receipt.v1".to_string(),
        repos: receipts,
        total_commits,
        total_blobs,
        total_refs,
        total_cobs,
        final_state_digest,
        receipt_digest,
    })
}

/// Materializes a verified ref tree from Aspen CAS back to `target_dir`, refusing symlinks and
/// failing closed on any BLAKE3 blob/tree/commit integrity mismatch.
pub fn export_git_ref(
    repo_name: &str,
    ref_name: &str,
    target_dir: &Path,
    store: &AspenVcsStore,
) -> Result<ExportTreeReceiptV1, VcsStoreError> {
    validate_repo_name(repo_name)?;
    validate_ref_name(ref_name)?;
    let Some(ref_rec) = store.state().get_ref(repo_name, ref_name) else {
        return Err(VcsStoreError::RefNotFound {
            repo: repo_name.to_string(),
            ref_name: ref_name.to_string(),
        });
    };
    export_commit_tree(repo_name, ref_name, &ref_rec.commit_digest, target_dir, store)
}

/// Materializes a verified commit's tree from Aspen CAS to `target_dir`.
pub fn export_commit_tree(
    repo_name: &str,
    ref_name: &str,
    commit_digest: &VcsDigest,
    target_dir: &Path,
    store: &AspenVcsStore,
) -> Result<ExportTreeReceiptV1, VcsStoreError> {
    let commit = store.get_commit(commit_digest)?;
    let tree = store.get_tree(&commit.tree_digest)?;
    ensure_dir_no_symlink(target_dir)?;

    let mut files_exported = 0u64;
    let mut bytes_exported = 0u64;

    for entry in &tree.entries {
        if entry.mode == VcsFileMode::Symlink {
            return Err(VcsStoreError::SymlinkRejected {
                path: entry.path.clone(),
            });
        }
        let bytes = store.get_blob(&entry.blob_digest)?;
        if bytes.len() as u64 != entry.size_bytes {
            return Err(VcsStoreError::InvalidData {
                context: format!("export {}", entry.path),
                message: format!("blob length {} does not match tree entry size {}", bytes.len(), entry.size_bytes),
            });
        }
        write_verified_file(target_dir, &entry.path, &bytes)?;
        files_exported = files_exported.saturating_add(1);
        bytes_exported = bytes_exported.saturating_add(entry.size_bytes);
    }

    Ok(ExportTreeReceiptV1 {
        schema: "aspen.vcs.export-tree-receipt.v1".to_string(),
        repo: repo_name.to_string(),
        ref_name: ref_name.to_string(),
        commit_digest: commit.commit_digest,
        tree_digest: tree.digest,
        files_exported,
        bytes_exported,
    })
}

struct SingleCommitStats {
    trees_added: u64,
    blobs_added: u64,
}

fn import_single_commit(
    repo_name: &str,
    git_dir: &Path,
    commit_oid: &str,
    seen_blobs: &mut BTreeSet<VcsDigest>,
    seen_trees: &mut BTreeSet<VcsDigest>,
    store: &mut AspenVcsStore,
) -> Result<SingleCommitStats, VcsStoreError> {
    let meta_raw =
        run_git(git_dir, &["show", "-s", "--format=%P%x00%an <%ae>%x00%at%x00%B", commit_oid], MAX_GIT_META_BYTES)?;
    let mut parts = meta_raw.splitn(4, |b| *b == 0);
    let (Some(parents_b), Some(author_b), Some(ts_b), Some(msg_b)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(VcsStoreError::InvalidData {
            context: format!("git show {commit_oid}"),
            message: "malformed commit metadata record".to_string(),
        });
    };

    let parents_str = String::from_utf8(parents_b.to_vec()).map_err(|err| VcsStoreError::InvalidData {
        context: "commit parents utf8".to_string(),
        message: err.to_string(),
    })?;
    let mut parents = Vec::new();
    for parent_git_oid in parents_str.split_whitespace() {
        validate_git_oid(parent_git_oid)?;
        let Some(parent_aspen) = store.lookup_aspen_by_git(repo_name, parent_git_oid)? else {
            return Err(VcsStoreError::InvalidData {
                context: format!("resolve parent {parent_git_oid} of {commit_oid}"),
                message: "parent commit not yet imported".to_string(),
            });
        };
        parents.push(parent_aspen);
    }

    let author = String::from_utf8_lossy(author_b).trim().to_string();
    let author = if author.is_empty() {
        "unknown <unknown@local>".to_string()
    } else {
        author
    };
    let ts_str = String::from_utf8_lossy(ts_b).trim().to_string();
    let timestamp_epoch = ts_str.parse::<u64>().unwrap_or(0);
    let message = String::from_utf8_lossy(msg_b).trim_end_matches('\n').to_string();

    let ls_tree_raw = run_git(git_dir, &["ls-tree", "-r", "-z", commit_oid], MAX_GIT_META_BYTES)?;
    let mut entries = Vec::new();
    let mut blobs_added = 0u64;
    let mut registered_digests = Vec::new();

    for record in ls_tree_raw.split(|b| *b == 0) {
        if record.is_empty() {
            continue;
        }
        let Some(tab_pos) = record.iter().position(|b| *b == b'\t') else {
            continue;
        };
        let header = String::from_utf8_lossy(&record[..tab_pos]);
        let path_str = String::from_utf8(record[tab_pos + 1..].to_vec()).map_err(|err| VcsStoreError::InvalidData {
            context: format!("ls-tree path utf8 in {commit_oid}"),
            message: err.to_string(),
        })?;

        let mut hdr_parts = header.split_whitespace();
        let (Some(mode_str), Some(obj_type), Some(blob_oid)) = (hdr_parts.next(), hdr_parts.next(), hdr_parts.next())
        else {
            continue;
        };
        if obj_type != "blob" {
            continue;
        }
        let Some(mode) = VcsFileMode::from_git_mode(mode_str) else {
            continue;
        };
        validate_git_oid(blob_oid)?;

        let blob_bytes = run_git(git_dir, &["cat-file", "blob", blob_oid], MAX_BLOB_BYTES)?;
        let expected_digest = VcsDigest::of_bytes(&blob_bytes);
        let stored_digest = store.put_blob(&blob_bytes)?;
        if stored_digest != expected_digest {
            return Err(VcsStoreError::IntegrityMismatch {
                object_kind: "blob",
                expected: expected_digest,
                actual: stored_digest,
            });
        }
        // Record bidirectional blob OID mapping.
        store.record_git_mapping(repo_name, blob_oid, &stored_digest)?;

        if seen_blobs.insert(stored_digest.clone()) {
            blobs_added = blobs_added.saturating_add(1);
            registered_digests.push(stored_digest.clone());
        }

        let entry = VcsTreeEntry::new(path_str, stored_digest, mode, blob_bytes.len() as u64)?;
        entries.push(entry);
    }

    let tree = VcsTree::from_entries(entries)?;
    let tree_digest = store.put_tree(&tree)?;
    let trees_added = u64::from(seen_trees.insert(tree_digest.clone()));

    let commit = VcsCommit::new(parents, tree_digest, author, timestamp_epoch, message, Some(commit_oid.to_string()))?;
    let commit_digest = store.put_commit(&commit)?;
    store.record_git_mapping(repo_name, commit_oid, &commit_digest)?;

    if !registered_digests.is_empty() {
        store.apply_command(VcsCommand::RegisterObjects {
            digests: registered_digests,
        })?;
    }
    store.apply_command(VcsCommand::RegisterCommit { commit })?;

    Ok(SingleCommitStats {
        trees_added,
        blobs_added,
    })
}

fn extract_cob_payload_json(
    git_dir: &Path,
    obj_type: &str,
    git_oid: &str,
    actor_id: &str,
    seen_blobs: &mut BTreeSet<VcsDigest>,
    blobs_imported: &mut u64,
    store: &mut AspenVcsStore,
) -> Result<String, VcsStoreError> {
    if obj_type == "blob" {
        let bytes = run_git(git_dir, &["cat-file", "blob", git_oid], MAX_BLOB_BYTES)?;
        let digest = store.put_blob(&bytes)?;
        if seen_blobs.insert(digest.clone()) {
            *blobs_imported = blobs_imported.saturating_add(1);
        }
        if let Ok(text) = String::from_utf8(bytes.clone())
            && serde_json::from_str::<serde_json::Value>(&text).is_ok()
        {
            return Ok(text);
        }
        return serde_json::to_string(&serde_json::json!({
            "git_oid": git_oid,
            "actor_id": actor_id,
            "blob_digest": digest,
            "size_bytes": bytes.len(),
        }))
        .map_err(|err| VcsStoreError::InvalidData {
            context: "encode COB blob envelope".to_string(),
            message: err.to_string(),
        });
    }

    if obj_type == "commit" {
        let ls_tree = run_git(git_dir, &["ls-tree", "-r", "-z", git_oid], MAX_GIT_META_BYTES)?;
        let mut entries_map: BTreeMap<String, serde_json::Value> = BTreeMap::new();
        for record in ls_tree.split(|b| *b == 0) {
            if record.is_empty() {
                continue;
            }
            let Some(tab_pos) = record.iter().position(|b| *b == b'\t') else {
                continue;
            };
            let header = String::from_utf8_lossy(&record[..tab_pos]);
            let path = String::from_utf8_lossy(&record[tab_pos + 1..]).to_string();
            let mut parts = header.split_whitespace();
            let (Some(_mode), Some(entry_type), Some(entry_oid)) = (parts.next(), parts.next(), parts.next()) else {
                continue;
            };
            if entry_type != "blob" {
                continue;
            }
            validate_git_oid(entry_oid)?;
            let blob_bytes = run_git(git_dir, &["cat-file", "blob", entry_oid], MAX_BLOB_BYTES)?;
            let blob_digest = store.put_blob(&blob_bytes)?;
            if seen_blobs.insert(blob_digest.clone()) {
                *blobs_imported = blobs_imported.saturating_add(1);
            }
            let parsed_json = String::from_utf8(blob_bytes.clone())
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
            entries_map.insert(
                path,
                serde_json::json!({
                    "blob_digest": blob_digest,
                    "size_bytes": blob_bytes.len(),
                    "json": parsed_json,
                }),
            );
        }
        return serde_json::to_string(&serde_json::json!({
            "git_oid": git_oid,
            "actor_id": actor_id,
            "entries": entries_map,
        }))
        .map_err(|err| VcsStoreError::InvalidData {
            context: "encode COB commit envelope".to_string(),
            message: err.to_string(),
        });
    }

    serde_json::to_string(&serde_json::json!({
        "git_oid": git_oid,
        "object_type": obj_type,
        "actor_id": actor_id,
    }))
    .map_err(|err| VcsStoreError::InvalidData {
        context: "encode COB fallback envelope".to_string(),
        message: err.to_string(),
    })
}

/// Parses `refs/namespaces/<actor_id>/refs/cobs/<cob_type>/<object_id>`.
#[must_use]
pub fn parse_radicle_cob_ref(ref_name: &str) -> Option<(String, String, String)> {
    let rest = ref_name.strip_prefix("refs/namespaces/")?;
    let (actor_id, cob_tail) = rest.split_once("/refs/cobs/")?;
    let (cob_type, object_id) = cob_tail.rsplit_once('/')?;
    if actor_id.is_empty() || cob_type.is_empty() || object_id.is_empty() {
        return None;
    }
    Some((actor_id.to_string(), cob_type.to_string(), object_id.to_string()))
}

fn peel_tag_to_commit(git_dir: &Path, tag_oid: &str) -> Result<String, VcsStoreError> {
    let peeled_spec = format!("{tag_oid}^{{commit}}");
    let out = run_git(git_dir, &["rev-parse", "--verify", &peeled_spec], 256)?;
    let oid = String::from_utf8_lossy(&out).trim().to_string();
    validate_git_oid(&oid)?;
    Ok(oid)
}

fn resolve_git_dir(path: &Path) -> Result<PathBuf, VcsStoreError> {
    reject_if_symlink(path)?;
    let dot_git = path.join(".git");
    if dot_git.is_dir() {
        reject_if_symlink(&dot_git)?;
        return Ok(dot_git);
    }
    if path.join("HEAD").is_file() && path.join("objects").is_dir() {
        return Ok(path.to_path_buf());
    }
    Err(VcsStoreError::InvalidData {
        context: format!("resolve git dir {}", path.display()),
        message: "path is neither a Git working tree nor a bare Git repository".to_string(),
    })
}

/// Computes the sorted list of relative paths added, modified, or deleted between two commits.
fn compute_touched_paths(
    store: &AspenVcsStore,
    old_commit_digest: &VcsDigest,
    new_commit_digest: &VcsDigest,
) -> Result<Vec<String>, VcsStoreError> {
    let old_commit = store.get_commit(old_commit_digest)?;
    let new_commit = store.get_commit(new_commit_digest)?;
    if old_commit.tree_digest == new_commit.tree_digest {
        return Ok(Vec::new());
    }
    let old_tree = store.get_tree(&old_commit.tree_digest)?;
    let new_tree = store.get_tree(&new_commit.tree_digest)?;

    let mut old_by_path: BTreeMap<&str, &VcsTreeEntry> = BTreeMap::new();
    for entry in &old_tree.entries {
        old_by_path.insert(entry.path.as_str(), entry);
    }
    let mut new_by_path: BTreeMap<&str, &VcsTreeEntry> = BTreeMap::new();
    for entry in &new_tree.entries {
        new_by_path.insert(entry.path.as_str(), entry);
    }

    let mut touched = BTreeSet::new();
    for (path, old_entry) in &old_by_path {
        match new_by_path.get(path) {
            None => {
                touched.insert((*path).to_string());
            }
            Some(new_entry)
                if new_entry.blob_digest != old_entry.blob_digest
                    || new_entry.mode != old_entry.mode
                    || new_entry.size_bytes != old_entry.size_bytes =>
            {
                touched.insert((*path).to_string());
            }
            Some(_) => {}
        }
    }
    for path in new_by_path.keys() {
        if !old_by_path.contains_key(path) {
            touched.insert((*path).to_string());
        }
    }
    Ok(touched.into_iter().collect())
}

/// Executes `git` safely without shell interpolation and with bounded stdout/stderr reads.
pub fn run_git(git_dir: &Path, args: &[&str], max_stdout: usize) -> Result<Vec<u8>, VcsStoreError> {
    let mut cmd = Command::new("git");
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .arg("--git-dir")
        .arg(git_dir)
        .arg("--no-replace-objects")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|err| VcsStoreError::Io {
        context: format!("spawn git {args:?}"),
        message: err.to_string(),
    })?;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let (stdout_res, stderr_buf): (Result<Vec<u8>, VcsStoreError>, Vec<u8>) = std::thread::scope(|scope| {
        let stderr_handle = scope.spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut stderr) = stderr_pipe {
                // Drain up to MAX_STDERR_BYTES into `buf`, then discard any excess bytes so
                // the child process can never block on a full stderr pipe.
                let mut limited = (&mut stderr).take(MAX_STDERR_BYTES as u64);
                let _ = limited.read_to_end(&mut buf);
                let mut sink = std::io::sink();
                let _ = std::io::copy(&mut stderr, &mut sink);
            }
            buf
        });

        let stdout_res = (|| -> Result<Vec<u8>, VcsStoreError> {
            let mut stdout_buf = Vec::new();
            if let Some(stdout) = stdout_pipe {
                let mut limited = stdout.take((max_stdout as u64).saturating_add(1));
                limited.read_to_end(&mut stdout_buf).map_err(|err| VcsStoreError::Io {
                    context: format!("read git stdout {args:?}"),
                    message: err.to_string(),
                })?;
                if stdout_buf.len() > max_stdout {
                    let _ = child.kill();
                    return Err(VcsStoreError::OutputLimitExceeded {
                        program: "git",
                        limit_bytes: max_stdout,
                    });
                }
            }
            Ok(stdout_buf)
        })();

        let stderr_buf = stderr_handle.join().unwrap_or_default();
        (stdout_res, stderr_buf)
    });

    let stdout_buf = match stdout_res {
        Ok(buf) => buf,
        Err(err) => {
            let _ = child.wait();
            return Err(err);
        }
    };

    let status = child.wait().map_err(|err| VcsStoreError::Io {
        context: format!("wait git {args:?}"),
        message: err.to_string(),
    })?;

    if !status.success() {
        return Err(VcsStoreError::SubprocessFailed {
            program: "git",
            args: args.iter().map(|s| (*s).to_string()).collect(),
            status: status.code(),
            stderr: String::from_utf8_lossy(&stderr_buf).trim().to_string(),
        });
    }
    Ok(stdout_buf)
}
