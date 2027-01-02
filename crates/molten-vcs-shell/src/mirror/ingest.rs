const MAX_IMPORT_REFS: usize = 1_000_000;

struct GitRefEntry {
    ref_name: String,
    obj_type: String,
    git_oid: String,
}

struct ImportAcc<'a> {
    repo_name: &'a str,
    git_dir: &'a std::path::Path,
    proof_bundle: Option<molten_vcs_core::ProofCarryingMergeBundle>,
    counts: super::receipts::MigrationCounts,
    seen_blobs: std::collections::BTreeSet<molten_vcs_core::ContentDigest>,
    seen_trees: std::collections::BTreeSet<molten_vcs_core::ContentDigest>,
}

/// Imports refs (`refs/heads/*`, `refs/tags/*`), reachable commits, trees, blobs, and Radicle COB
/// refs (`refs/namespaces/*/refs/cobs/*`) from a Git repository into Aspen CAS +
/// `RepositoryStateMachine`.
pub fn import_git_repo(
    repo_name: &str,
    git_dir: &std::path::Path,
    store: &mut crate::store::AspenRepositoryStore,
) -> Result<super::receipts::MigrationReceiptV1, crate::store::RepositoryStoreError> {
    import_git_repo_with_proof(repo_name, git_dir, None, store)
}

/// Imports a Git repository, optionally supplying a [`molten_vcs_core::ProofCarryingMergeBundle`]
/// for advancing already-existing protected branches.
pub fn import_git_repo_with_proof(
    repo_name: &str,
    git_dir: &std::path::Path,
    proof_bundle: Option<molten_vcs_core::ProofCarryingMergeBundle>,
    store: &mut crate::store::AspenRepositoryStore,
) -> Result<super::receipts::MigrationReceiptV1, crate::store::RepositoryStoreError> {
    molten_vcs_core::validate_repo_name(repo_name)?;
    let resolved_git_dir = super::process::resolve_git_dir(git_dir)?;
    let (standard_refs, cob_refs) = batch::collect_git_refs(&resolved_git_dir)?;

    let mut acc = ImportAcc {
        repo_name,
        git_dir: &resolved_git_dir,
        proof_bundle,
        counts: super::receipts::MigrationCounts {
            commits_imported: 0,
            trees_imported: 0,
            blobs_imported: 0,
            refs_imported: 0,
            cobs_imported: 0,
        },
        seen_blobs: std::collections::BTreeSet::new(),
        seen_trees: std::collections::BTreeSet::new(),
    };

    for entry in standard_refs {
        import_standard_ref(&entry, &mut acc, store)?;
    }
    for entry in cob_refs {
        import_cob_ref(&entry, &mut acc, store)?;
    }

    let state_digest = store.state().state_digest();
    debug_assert!(!repo_name.is_empty());
    debug_assert!(!state_digest.as_str().is_empty());
    Ok(super::receipts::MigrationReceiptV1::build(repo_name.to_string(), acc.counts, state_digest))
}

mod batch;

pub use batch::migrate_fleet;

fn utf8_field(bytes: &[u8], context: &str) -> Result<String, crate::store::RepositoryStoreError> {
    String::from_utf8(bytes.to_vec()).map_err(|err| crate::store::RepositoryStoreError::InvalidData {
        context: context.to_string(),
        message: err.to_string(),
    })
}

fn import_standard_ref(
    entry: &GitRefEntry,
    acc: &mut ImportAcc<'_>,
    store: &mut crate::store::AspenRepositoryStore,
) -> Result<(), crate::store::RepositoryStoreError> {
    let target_commit_oid = if entry.obj_type == "commit" {
        entry.git_oid.clone()
    } else if entry.obj_type == "tag" {
        super::process::peel_tag_to_commit(acc.git_dir, &entry.git_oid)?
    } else {
        return Ok(());
    };

    let rev_list_raw = super::process::run_git(
        acc.git_dir,
        &["rev-list", "--reverse", "--topo-order", &target_commit_oid],
        super::process::MAX_GIT_META_BYTES,
    )?;
    let rev_list_str = utf8_field(&rev_list_raw, "git rev-list utf8")?;

    for commit_oid in rev_list_str.lines().filter(|l| !l.is_empty()) {
        molten_vcs_core::validate_git_oid(commit_oid)?;
        let key = crate::store::GitOidKey {
            repo: acc.repo_name,
            git_oid: commit_oid,
        };
        if store.lookup_aspen_by_git(key)?.is_some() {
            continue;
        }
        let target = super::rev::CommitTarget {
            repo_name: acc.repo_name,
            commit_oid,
        };
        let imported = super::rev::import_single_commit(target, acc.git_dir, &mut super::rev::ImportTracker {
            seen_blobs: &mut acc.seen_blobs,
            seen_trees: &mut acc.seen_trees,
            store,
        })?;
        acc.counts.commits_imported = acc.counts.commits_imported.saturating_add(1);
        acc.counts.trees_imported = acc.counts.trees_imported.saturating_add(imported.trees_added);
        acc.counts.blobs_imported = acc.counts.blobs_imported.saturating_add(imported.blobs_added);
    }

    let head_key = crate::store::GitOidKey {
        repo: acc.repo_name,
        git_oid: &target_commit_oid,
    };
    let Some(head_digest) = store.lookup_aspen_by_git(head_key)? else {
        return Err(crate::store::RepositoryStoreError::InvalidData {
            context: "resolve imported head commit".to_string(),
            message: format!("commit {target_commit_oid} missing after import"),
        });
    };
    debug_assert!(!target_commit_oid.is_empty());
    debug_assert!(!head_digest.as_str().is_empty());
    apply_imported_ref(&entry.ref_name, head_digest, target_commit_oid, acc, store)
}

fn apply_imported_ref(
    ref_name: &str,
    head_digest: molten_vcs_core::ContentDigest,
    target_commit_oid: String,
    acc: &mut ImportAcc<'_>,
    store: &mut crate::store::AspenRepositoryStore,
) -> Result<(), crate::store::RepositoryStoreError> {
    let ref_key = molten_vcs_core::RefKey {
        repo: acc.repo_name,
        ref_name,
    };
    let cmd = match store.state().get_ref(ref_key).map(|r| r.commit_digest.clone()) {
        None => molten_vcs_core::RepositoryCommand::BootstrapImportRef {
            repo: acc.repo_name.to_string(),
            ref_name: ref_name.to_string(),
            commit_digest: head_digest,
            git_oid: target_commit_oid,
        },
        Some(old) if old == head_digest => return Ok(()),
        Some(old) => molten_vcs_core::RepositoryCommand::AdvanceRef {
            repo: acc.repo_name.to_string(),
            ref_name: ref_name.to_string(),
            expected_old: Some(old.clone()),
            touched_paths: super::rev::compute_touched_paths(store, &old, &head_digest)?,
            new_commit: head_digest,
            proof_bundle: acc.proof_bundle.clone(),
            allow_force: false,
        },
    };
    store.apply_command(cmd)?;
    acc.counts.refs_imported = acc.counts.refs_imported.saturating_add(1);
    debug_assert!(!ref_name.is_empty());
    debug_assert!(acc.counts.refs_imported > 0);
    Ok(())
}

fn import_cob_ref(
    entry: &GitRefEntry,
    acc: &mut ImportAcc<'_>,
    store: &mut crate::store::AspenRepositoryStore,
) -> Result<(), crate::store::RepositoryStoreError> {
    let Some((actor_id, cob_type, object_id)) = super::collab::parse_radicle_cob_ref(&entry.ref_name) else {
        return Ok(());
    };
    let payload_json = super::collab::extract_cob_payload_json(
        &super::collab::ObjectExtractTarget {
            git_dir: acc.git_dir,
            obj_type: &entry.obj_type,
            git_oid: &entry.git_oid,
            actor_id: &actor_id,
        },
        &mut acc.seen_blobs,
        &mut acc.counts.blobs_imported,
        store,
    )?;
    let payload_digest = molten_vcs_core::ContentDigest::of_bytes(payload_json.as_bytes());
    let current = store.state().get_cob(molten_vcs_core::CobKey {
        repo: acc.repo_name,
        cob_type: &cob_type,
        object_id: &object_id,
    });
    if let Some(existing) = current
        && existing.payload_digest == payload_digest
    {
        return Ok(());
    }
    let expected_epoch = current.map_or(0, |c| c.epoch);
    store.apply_command(molten_vcs_core::RepositoryCommand::UpsertCob {
        repo: acc.repo_name.to_string(),
        cob_type,
        object_id,
        actor_id,
        expected_epoch,
        payload_digest,
        payload_json,
    })?;
    acc.counts.cobs_imported = acc.counts.cobs_imported.saturating_add(1);
    debug_assert!(!entry.ref_name.is_empty());
    debug_assert!(acc.counts.cobs_imported > 0);
    Ok(())
}
