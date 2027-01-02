const MAX_COMMIT_PARENTS: usize = 256;

pub(super) struct SingleCommitStats {
    pub(super) trees_added: u64,
    pub(super) blobs_added: u64,
}

pub(super) struct ImportTracker<'a> {
    pub(super) seen_blobs: &'a mut std::collections::BTreeSet<molten_vcs_core::ContentDigest>,
    pub(super) seen_trees: &'a mut std::collections::BTreeSet<molten_vcs_core::ContentDigest>,
    pub(super) store: &'a mut crate::store::AspenRepositoryStore,
}

struct ParsedCommitMeta {
    parents: Vec<molten_vcs_core::ContentDigest>,
    author: String,
    timestamp_epoch: u64,
    message: String,
}

#[derive(Clone, Copy)]
pub(super) struct CommitTarget<'a> {
    pub(super) repo_name: &'a str,
    pub(super) commit_oid: &'a str,
}

pub(super) fn import_single_commit(
    target: CommitTarget<'_>,
    git_dir: &std::path::Path,
    tracker: &mut ImportTracker<'_>,
) -> Result<SingleCommitStats, crate::store::RepositoryStoreError> {
    let meta = parse_commit_metadata(target, git_dir, tracker.store)?;
    let (entries, blobs_added, registered_digests) = import_commit_tree_entries(target, git_dir, tracker)?;

    let tree = molten_vcs_core::TreeSnapshot::from_entries(entries)?;
    let tree_digest = tracker.store.put_tree(&tree)?;
    let trees_added = u64::from(tracker.seen_trees.insert(tree_digest.clone()));

    let commit = molten_vcs_core::CommitRecord::new(molten_vcs_core::RevisionDraft {
        parents: meta.parents,
        tree_digest,
        author: meta.author,
        timestamp_epoch: meta.timestamp_epoch,
        message: meta.message,
        git_oid: Some(target.commit_oid.to_string()),
    })?;
    let commit_digest = tracker.store.put_commit(&commit)?;
    tracker.store.record_git_mapping(
        crate::store::GitOidKey {
            repo: target.repo_name,
            git_oid: target.commit_oid,
        },
        &commit_digest,
    )?;

    if !registered_digests.is_empty() {
        tracker.store.apply_command(molten_vcs_core::RepositoryCommand::RegisterObjects {
            digests: registered_digests,
        })?;
    }
    tracker.store.apply_command(molten_vcs_core::RepositoryCommand::RegisterCommit { commit })?;

    debug_assert!(!commit_digest.as_str().is_empty());
    debug_assert!(tracker.seen_trees.contains(&tree.digest));
    Ok(SingleCommitStats {
        trees_added,
        blobs_added,
    })
}

fn parse_commit_metadata(
    target: CommitTarget<'_>,
    git_dir: &std::path::Path,
    store: &crate::store::AspenRepositoryStore,
) -> Result<ParsedCommitMeta, crate::store::RepositoryStoreError> {
    let CommitTarget { repo_name, commit_oid } = target;
    let meta_raw = super::process::run_git(
        git_dir,
        &["show", "-s", "--format=%P%x00%an <%ae>%x00%at%x00%B", commit_oid],
        super::process::MAX_GIT_META_BYTES,
    )?;
    let mut parts = meta_raw.splitn(4, |b| *b == 0);
    let (Some(parents_b), Some(author_b), Some(ts_b), Some(msg_b)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(crate::store::RepositoryStoreError::InvalidData {
            context: format!("git show {commit_oid}"),
            message: "malformed commit metadata record".to_string(),
        });
    };

    let parents_str =
        String::from_utf8(parents_b.to_vec()).map_err(|err| crate::store::RepositoryStoreError::InvalidData {
            context: "commit parents utf8".to_string(),
            message: err.to_string(),
        })?;
    let parent_oids: Vec<&str> = parents_str.split_whitespace().collect();
    if parent_oids.len() > MAX_COMMIT_PARENTS {
        return Err(crate::store::RepositoryStoreError::Model(molten_vcs_core::ModelError::PayloadTooLarge {
            kind: "commit_parents".to_string(),
            actual: parent_oids.len(),
            max: MAX_COMMIT_PARENTS,
        }));
    }
    let mut parents = Vec::with_capacity(parent_oids.len());
    for parent_git_oid in parent_oids {
        molten_vcs_core::validate_git_oid(parent_git_oid)?;
        let Some(parent_aspen) = store.lookup_aspen_by_git(crate::store::GitOidKey {
            repo: repo_name,
            git_oid: parent_git_oid,
        })?
        else {
            return Err(crate::store::RepositoryStoreError::InvalidData {
                context: format!("resolve parent {parent_git_oid} of {commit_oid}"),
                message: "parent commit not yet imported".to_string(),
            });
        };
        parents.push(parent_aspen);
    }

    let author_raw = String::from_utf8_lossy(author_b).trim().to_string();
    let author = if author_raw.is_empty() {
        "unknown <unknown@local>".to_string()
    } else {
        author_raw
    };
    let timestamp_epoch = String::from_utf8_lossy(ts_b).trim().parse::<u64>().unwrap_or(0);
    let message = String::from_utf8_lossy(msg_b).trim_end_matches('\n').to_string();
    debug_assert!(parents.len() <= MAX_COMMIT_PARENTS);
    debug_assert!(!author.is_empty());
    Ok(ParsedCommitMeta {
        parents,
        author,
        timestamp_epoch,
        message,
    })
}

fn import_commit_tree_entries(
    target: CommitTarget<'_>,
    git_dir: &std::path::Path,
    tracker: &mut ImportTracker<'_>,
) -> Result<
    (Vec<molten_vcs_core::TreeEntry>, u64, Vec<molten_vcs_core::ContentDigest>),
    crate::store::RepositoryStoreError,
> {
    let CommitTarget { repo_name, commit_oid } = target;
    let ls_tree_raw =
        super::process::run_git(git_dir, &["ls-tree", "-r", "-z", commit_oid], super::process::MAX_GIT_META_BYTES)?;
    let ls_tree_count = ls_tree_raw.split(|b| *b == 0).filter(|r| !r.is_empty()).count();
    if ls_tree_count > molten_vcs_core::MAX_TREE_ENTRIES {
        return Err(crate::store::RepositoryStoreError::Model(molten_vcs_core::ModelError::PayloadTooLarge {
            kind: "tree_entries".to_string(),
            actual: ls_tree_count,
            max: molten_vcs_core::MAX_TREE_ENTRIES,
        }));
    }
    let mut entries = Vec::with_capacity(ls_tree_count);
    let mut blobs_added = 0u64;
    let mut registered_digests = Vec::with_capacity(ls_tree_count);

    for record in ls_tree_raw.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let Some((path_str, mode, blob_oid)) = parse_tree_blob_record(record, commit_oid)? else {
            continue;
        };
        let blob_bytes =
            super::process::run_git(git_dir, &["cat-file", "blob", &blob_oid], crate::store::MAX_BLOB_BYTES as u64)?;
        let expected_digest = molten_vcs_core::ContentDigest::of_bytes(&blob_bytes);
        let stored_digest = tracker.store.put_blob(&blob_bytes)?;
        if stored_digest != expected_digest {
            return Err(crate::store::RepositoryStoreError::IntegrityMismatch {
                object_kind: "blob",
                expected: expected_digest,
                actual: stored_digest,
            });
        }
        tracker.store.record_git_mapping(
            crate::store::GitOidKey {
                repo: repo_name,
                git_oid: &blob_oid,
            },
            &stored_digest,
        )?;
        if tracker.seen_blobs.insert(stored_digest.clone()) {
            blobs_added = blobs_added.saturating_add(1);
            registered_digests.push(stored_digest.clone());
        }
        entries.push(molten_vcs_core::TreeEntry::new(path_str, stored_digest, mode, blob_bytes.len() as u64)?);
    }
    debug_assert!(ls_tree_count <= molten_vcs_core::MAX_TREE_ENTRIES);
    debug_assert!(entries.len() <= ls_tree_count);
    Ok((entries, blobs_added, registered_digests))
}

fn parse_tree_blob_record(
    record: &[u8],
    commit_oid: &str,
) -> Result<Option<(String, molten_vcs_core::FileMode, String)>, crate::store::RepositoryStoreError> {
    let Some(tab_pos) = record.iter().position(|b| *b == b'\t') else {
        return Ok(None);
    };
    let header = String::from_utf8_lossy(&record[..tab_pos]);
    let path_str = String::from_utf8(record[tab_pos.saturating_add(1)..].to_vec()).map_err(|err| {
        crate::store::RepositoryStoreError::InvalidData {
            context: format!("ls-tree path utf8 in {commit_oid}"),
            message: err.to_string(),
        }
    })?;
    let mut hdr_parts = header.split_whitespace();
    let (Some(mode_str), Some(obj_type), Some(blob_oid)) = (hdr_parts.next(), hdr_parts.next(), hdr_parts.next())
    else {
        return Ok(None);
    };
    if obj_type != "blob" {
        return Ok(None);
    }
    let Some(mode) = molten_vcs_core::FileMode::from_git_mode(mode_str) else {
        return Ok(None);
    };
    molten_vcs_core::validate_git_oid(blob_oid)?;
    debug_assert_eq!(obj_type, "blob");
    debug_assert!(!blob_oid.is_empty());
    Ok(Some((path_str, mode, blob_oid.to_string())))
}

/// Computes the sorted list of relative paths added, modified, or deleted between two commits.
pub(super) fn compute_touched_paths(
    store: &crate::store::AspenRepositoryStore,
    old_commit_digest: &molten_vcs_core::ContentDigest,
    new_commit_digest: &molten_vcs_core::ContentDigest,
) -> Result<Vec<String>, crate::store::RepositoryStoreError> {
    let old_commit = store.get_commit(old_commit_digest)?;
    let new_commit = store.get_commit(new_commit_digest)?;
    if old_commit.tree_digest == new_commit.tree_digest {
        return Ok(Vec::new());
    }
    let old_tree = store.get_tree(&old_commit.tree_digest)?;
    let new_tree = store.get_tree(&new_commit.tree_digest)?;

    let old_by_path: std::collections::BTreeMap<&str, &molten_vcs_core::TreeEntry> =
        old_tree.entries.iter().map(|entry| (entry.path.as_str(), entry)).collect();
    let new_by_path: std::collections::BTreeMap<&str, &molten_vcs_core::TreeEntry> =
        new_tree.entries.iter().map(|entry| (entry.path.as_str(), entry)).collect();

    let mut touched = std::collections::BTreeSet::new();
    for (&path, old_entry) in &old_by_path {
        match new_by_path.get(path) {
            None => {
                touched.insert(path);
            }
            Some(new_entry)
                if new_entry.blob_digest != old_entry.blob_digest
                    || new_entry.mode != old_entry.mode
                    || new_entry.size_bytes != old_entry.size_bytes =>
            {
                touched.insert(path);
            }
            Some(_) => {}
        }
    }
    for &path in new_by_path.keys() {
        if !old_by_path.contains_key(path) {
            touched.insert(path);
        }
    }
    debug_assert_ne!(old_commit.tree_digest, new_commit.tree_digest);
    debug_assert!(touched.len() <= old_by_path.len().saturating_add(new_by_path.len()));
    Ok(touched.into_iter().map(str::to_string).collect())
}
