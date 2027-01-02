pub(super) struct ObjectExtractTarget<'a> {
    pub(super) git_dir: &'a std::path::Path,
    pub(super) obj_type: &'a str,
    pub(super) git_oid: &'a str,
    pub(super) actor_id: &'a str,
}

pub(super) fn extract_cob_payload_json(
    target: &ObjectExtractTarget<'_>,
    seen_blobs: &mut std::collections::BTreeSet<molten_vcs_core::ContentDigest>,
    blobs_imported: &mut u64,
    store: &mut crate::store::AspenRepositoryStore,
) -> Result<String, crate::store::RepositoryStoreError> {
    if target.obj_type == "blob" {
        return extract_blob_cob_json(target, seen_blobs, blobs_imported, store);
    }
    if target.obj_type == "commit" {
        return extract_commit_cob_json(target, seen_blobs, blobs_imported, store);
    }
    serde_json::to_string(&serde_json::json!({
        "git_oid": target.git_oid,
        "object_type": target.obj_type,
        "actor_id": target.actor_id,
    }))
    .map_err(|err| crate::store::RepositoryStoreError::InvalidData {
        context: "encode COB fallback envelope".to_string(),
        message: err.to_string(),
    })
}

fn extract_blob_cob_json(
    target: &ObjectExtractTarget<'_>,
    seen_blobs: &mut std::collections::BTreeSet<molten_vcs_core::ContentDigest>,
    blobs_imported: &mut u64,
    store: &mut crate::store::AspenRepositoryStore,
) -> Result<String, crate::store::RepositoryStoreError> {
    let bytes = super::process::run_git(
        target.git_dir,
        &["cat-file", "blob", target.git_oid],
        crate::store::MAX_BLOB_BYTES as u64,
    )?;
    let digest = store.put_blob(&bytes)?;
    if seen_blobs.insert(digest.clone()) {
        *blobs_imported = blobs_imported.saturating_add(1);
    }
    debug_assert!(seen_blobs.contains(&digest));
    debug_assert!(!target.git_oid.is_empty());
    if let Ok(text) = String::from_utf8(bytes.clone())
        && serde_json::from_str::<serde_json::Value>(&text).is_ok()
    {
        return Ok(text);
    }
    serde_json::to_string(&serde_json::json!({
        "git_oid": target.git_oid,
        "actor_id": target.actor_id,
        "blob_digest": digest,
        "size_bytes": bytes.len(),
    }))
    .map_err(|err| crate::store::RepositoryStoreError::InvalidData {
        context: "encode COB blob envelope".to_string(),
        message: err.to_string(),
    })
}

fn extract_commit_cob_json(
    target: &ObjectExtractTarget<'_>,
    seen_blobs: &mut std::collections::BTreeSet<molten_vcs_core::ContentDigest>,
    blobs_imported: &mut u64,
    store: &mut crate::store::AspenRepositoryStore,
) -> Result<String, crate::store::RepositoryStoreError> {
    let ls_tree = super::process::run_git(
        target.git_dir,
        &["ls-tree", "-r", "-z", target.git_oid],
        super::process::MAX_GIT_META_BYTES,
    )?;
    let record_count = ls_tree.split(|b| *b == 0).filter(|r| !r.is_empty()).count();
    if record_count > molten_vcs_core::MAX_TREE_ENTRIES {
        return Err(crate::store::RepositoryStoreError::Model(molten_vcs_core::ModelError::PayloadTooLarge {
            kind: "cob_tree_entries".to_string(),
            actual: record_count,
            max: molten_vcs_core::MAX_TREE_ENTRIES,
        }));
    }
    let mut entries_vec: Vec<(String, serde_json::Value)> = Vec::with_capacity(record_count);
    for record in ls_tree.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        if let Some(entry) = extract_cob_tree_blob(target.git_dir, record, (seen_blobs, blobs_imported), store)? {
            entries_vec.push(entry);
        }
    }
    let entries_map: std::collections::BTreeMap<String, serde_json::Value> = entries_vec.into_iter().collect();
    debug_assert!(record_count <= molten_vcs_core::MAX_TREE_ENTRIES);
    debug_assert!(entries_map.len() <= record_count);
    serde_json::to_string(&serde_json::json!({
        "git_oid": target.git_oid,
        "actor_id": target.actor_id,
        "entries": entries_map,
    }))
    .map_err(|err| crate::store::RepositoryStoreError::InvalidData {
        context: "encode COB commit envelope".to_string(),
        message: err.to_string(),
    })
}

fn extract_cob_tree_blob(
    git_dir: &std::path::Path,
    record: &[u8],
    tracking: (&mut std::collections::BTreeSet<molten_vcs_core::ContentDigest>, &mut u64),
    store: &mut crate::store::AspenRepositoryStore,
) -> Result<Option<(String, serde_json::Value)>, crate::store::RepositoryStoreError> {
    let Some(tab_pos) = record.iter().position(|b| *b == b'\t') else {
        return Ok(None);
    };
    let header = String::from_utf8_lossy(&record[..tab_pos]);
    let path = String::from_utf8_lossy(&record[tab_pos.saturating_add(1)..]).to_string();
    let mut parts = header.split_whitespace();
    let (Some(_mode), Some(entry_type), Some(entry_oid)) = (parts.next(), parts.next(), parts.next()) else {
        return Ok(None);
    };
    if entry_type != "blob" {
        return Ok(None);
    }
    molten_vcs_core::validate_git_oid(entry_oid)?;
    let blob_bytes =
        super::process::run_git(git_dir, &["cat-file", "blob", entry_oid], crate::store::MAX_BLOB_BYTES as u64)?;
    let blob_digest = store.put_blob(&blob_bytes)?;
    if tracking.0.insert(blob_digest.clone()) {
        *tracking.1 = tracking.1.saturating_add(1);
    }
    let parsed_json = String::from_utf8(blob_bytes.clone())
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
    debug_assert_eq!(entry_type, "blob");
    debug_assert!(tracking.0.contains(&blob_digest));
    Ok(Some((
        path,
        serde_json::json!({
            "blob_digest": blob_digest,
            "size_bytes": blob_bytes.len(),
            "json": parsed_json,
        }),
    )))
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
