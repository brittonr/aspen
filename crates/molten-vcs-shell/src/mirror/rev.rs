const MAX_COMMIT_PARENTS: usize = 256;

pub(super) struct SingleCommitStats {
    pub(super) trees_added: u64,
    pub(super) blobs_added: u64,
}

pub(super) struct ImportTracker<'a> {
    pub(super) seen_blobs: &'a mut std::collections::BTreeSet<molten_vcs_core::VcsDigest>,
    pub(super) seen_trees: &'a mut std::collections::BTreeSet<molten_vcs_core::VcsDigest>,
    pub(super) store: &'a mut crate::store::AspenVcsStore,
}

pub(super) fn import_single_commit(
    repo_name: &str,
    git_dir: &std::path::Path,
    commit_oid: &str,
    tracker: &mut ImportTracker<'_>,
) -> Result<SingleCommitStats, crate::store::VcsStoreError> {
    let seen_blobs = &mut *tracker.seen_blobs;
    let seen_trees = &mut *tracker.seen_trees;
    let store = &mut *tracker.store;
    let meta_raw = super::process::run_git(
        git_dir,
        &["show", "-s", "--format=%P%x00%an <%ae>%x00%at%x00%B", commit_oid],
        super::process::MAX_GIT_META_BYTES,
    )?;
    let mut parts = meta_raw.splitn(4, |b| *b == 0);
    let (Some(parents_b), Some(author_b), Some(ts_b), Some(msg_b)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(crate::store::VcsStoreError::InvalidData {
            context: format!("git show {commit_oid}"),
            message: "malformed commit metadata record".to_string(),
        });
    };

    let parents_str =
        String::from_utf8(parents_b.to_vec()).map_err(|err| crate::store::VcsStoreError::InvalidData {
            context: "commit parents utf8".to_string(),
            message: err.to_string(),
        })?;
    let parent_oids: Vec<&str> = parents_str.split_whitespace().collect();
    if parent_oids.len() > MAX_COMMIT_PARENTS {
        return Err(crate::store::VcsStoreError::Model(molten_vcs_core::VcsModelError::PayloadTooLarge {
            kind: "commit_parents".to_string(),
            actual: parent_oids.len(),
            max: MAX_COMMIT_PARENTS,
        }));
    }
    let mut parents = Vec::with_capacity(parent_oids.len());
    for parent_git_oid in parent_oids {
        molten_vcs_core::validate_git_oid(parent_git_oid)?;
        let Some(parent_aspen) = store.lookup_aspen_by_git(repo_name, parent_git_oid)? else {
            return Err(crate::store::VcsStoreError::InvalidData {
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

    let ls_tree_raw =
        super::process::run_git(git_dir, &["ls-tree", "-r", "-z", commit_oid], super::process::MAX_GIT_META_BYTES)?;
    let ls_tree_count = ls_tree_raw.split(|b| *b == 0).filter(|r| !r.is_empty()).count();
    if ls_tree_count > molten_vcs_core::MAX_TREE_ENTRIES {
        return Err(crate::store::VcsStoreError::Model(molten_vcs_core::VcsModelError::PayloadTooLarge {
            kind: "tree_entries".to_string(),
            actual: ls_tree_count,
            max: molten_vcs_core::MAX_TREE_ENTRIES,
        }));
    }
    let mut entries = Vec::with_capacity(ls_tree_count);
    let mut blobs_added = 0u64;
    let mut registered_digests = Vec::with_capacity(ls_tree_count);

    for record in ls_tree_raw.split(|b| *b == 0) {
        if record.is_empty() {
            continue;
        }
        let Some(tab_pos) = record.iter().position(|b| *b == b'\t') else {
            continue;
        };
        let header = String::from_utf8_lossy(&record[..tab_pos]);
        let path_str = String::from_utf8(record[tab_pos + 1..].to_vec()).map_err(|err| {
            crate::store::VcsStoreError::InvalidData {
                context: format!("ls-tree path utf8 in {commit_oid}"),
                message: err.to_string(),
            }
        })?;

        let mut hdr_parts = header.split_whitespace();
        let (Some(mode_str), Some(obj_type), Some(blob_oid)) = (hdr_parts.next(), hdr_parts.next(), hdr_parts.next())
        else {
            continue;
        };
        if obj_type != "blob" {
            continue;
        }
        let Some(mode) = molten_vcs_core::VcsFileMode::from_git_mode(mode_str) else {
            continue;
        };
        molten_vcs_core::validate_git_oid(blob_oid)?;

        let blob_bytes =
            super::process::run_git(git_dir, &["cat-file", "blob", blob_oid], crate::store::MAX_BLOB_BYTES as u64)?;
        let expected_digest = molten_vcs_core::VcsDigest::of_bytes(&blob_bytes);
        let stored_digest = store.put_blob(&blob_bytes)?;
        if stored_digest != expected_digest {
            return Err(crate::store::VcsStoreError::IntegrityMismatch {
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

        let entry = molten_vcs_core::VcsTreeEntry::new(path_str, stored_digest, mode, blob_bytes.len() as u64)?;
        entries.push(entry);
    }

    let tree = molten_vcs_core::VcsTree::from_entries(entries)?;
    let tree_digest = store.put_tree(&tree)?;
    let trees_added = u64::from(seen_trees.insert(tree_digest.clone()));

    let commit = molten_vcs_core::VcsCommit::new(molten_vcs_core::VcsRevisionDraft {
        parents,
        tree_digest,
        author,
        timestamp_epoch,
        message,
        git_oid: Some(commit_oid.to_string()),
    })?;
    let commit_digest = store.put_commit(&commit)?;
    store.record_git_mapping(repo_name, commit_oid, &commit_digest)?;

    if !registered_digests.is_empty() {
        store.apply_command(molten_vcs_core::VcsCommand::RegisterObjects {
            digests: registered_digests,
        })?;
    }
    store.apply_command(molten_vcs_core::VcsCommand::RegisterCommit { commit })?;

    Ok(SingleCommitStats {
        trees_added,
        blobs_added,
    })
}

/// Computes the sorted list of relative paths added, modified, or deleted between two commits.
pub(super) fn compute_touched_paths(
    store: &crate::store::AspenVcsStore,
    old_commit_digest: &molten_vcs_core::VcsDigest,
    new_commit_digest: &molten_vcs_core::VcsDigest,
) -> Result<Vec<String>, crate::store::VcsStoreError> {
    let old_commit = store.get_commit(old_commit_digest)?;
    let new_commit = store.get_commit(new_commit_digest)?;
    if old_commit.tree_digest == new_commit.tree_digest {
        return Ok(Vec::new());
    }
    let old_tree = store.get_tree(&old_commit.tree_digest)?;
    let new_tree = store.get_tree(&new_commit.tree_digest)?;

    let old_by_path: std::collections::BTreeMap<&str, &molten_vcs_core::VcsTreeEntry> =
        old_tree.entries.iter().map(|entry| (entry.path.as_str(), entry)).collect();
    let new_by_path: std::collections::BTreeMap<&str, &molten_vcs_core::VcsTreeEntry> =
        new_tree.entries.iter().map(|entry| (entry.path.as_str(), entry)).collect();

    let mut touched = std::collections::BTreeSet::new();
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
