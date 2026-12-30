use std::collections::BTreeSet;
use std::path::Path;
use std::path::PathBuf;

use molten_vcs_core::ProofCarryingMergeBundle;
use molten_vcs_core::VcsCommand;
use molten_vcs_core::VcsDigest;
use molten_vcs_core::VcsModelError;
use molten_vcs_core::validate_git_oid;
use molten_vcs_core::validate_ref_name;
use molten_vcs_core::validate_repo_name;

const MAX_IMPORT_REFS: usize = 1_000_000;

use super::cob::extract_cob_payload_json;
use super::cob::parse_radicle_cob_ref;
use super::commit::compute_touched_paths;
use super::commit::import_single_commit;
use super::process::MAX_GIT_META_BYTES;
use super::process::peel_tag_to_commit;
use super::process::resolve_git_dir;
use super::process::run_git;
use super::receipts::FLEET_RECEIPT_DOMAIN;
use super::receipts::FleetMigrationReceiptV1;
use super::receipts::MigrationReceiptV1;
use crate::store::AspenVcsStore;
use crate::store::VcsStoreError;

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

    let ref_line_count = refs_raw.split(|b| *b == b'\n').filter(|l| !l.is_empty()).count();
    if ref_line_count > MAX_IMPORT_REFS {
        return Err(VcsStoreError::Model(VcsModelError::PayloadTooLarge {
            kind: "git_import_refs".to_string(),
            actual: ref_line_count,
            max: MAX_IMPORT_REFS,
        }));
    }
    let mut standard_refs: Vec<(String, String, String)> = Vec::with_capacity(ref_line_count);
    let mut cob_refs: Vec<(String, String, String)> = Vec::with_capacity(ref_line_count);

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
            let imported =
                import_single_commit(repo_name, &resolved_git_dir, commit_oid, &mut super::commit::ImportTracker {
                    seen_blobs: &mut seen_blobs,
                    seen_trees: &mut seen_trees,
                    store,
                })?;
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
            &super::cob::ObjectExtractTarget {
                git_dir: &resolved_git_dir,
                obj_type: &obj_type,
                git_oid: &git_oid,
                actor_id: &actor_id,
            },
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
        super::receipts::MigrationCounts {
            commits_imported,
            trees_imported,
            blobs_imported,
            refs_imported,
            cobs_imported,
        },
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
