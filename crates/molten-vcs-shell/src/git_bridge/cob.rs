use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::Path;

use molten_vcs_core::MAX_TREE_ENTRIES;
use molten_vcs_core::VcsDigest;
use molten_vcs_core::VcsModelError;
use molten_vcs_core::validate_git_oid;

use super::process::MAX_GIT_META_BYTES;
use super::process::run_git;
use crate::store::AspenVcsStore;
use crate::store::MAX_BLOB_BYTES;
use crate::store::VcsStoreError;

pub(super) struct ObjectExtractTarget<'a> {
    pub(super) git_dir: &'a Path,
    pub(super) obj_type: &'a str,
    pub(super) git_oid: &'a str,
    pub(super) actor_id: &'a str,
}

pub(super) fn extract_cob_payload_json(
    target: &ObjectExtractTarget<'_>,
    seen_blobs: &mut BTreeSet<VcsDigest>,
    blobs_imported: &mut u64,
    store: &mut AspenVcsStore,
) -> Result<String, VcsStoreError> {
    let ObjectExtractTarget {
        git_dir,
        obj_type,
        git_oid,
        actor_id,
    } = *target;
    let max_blob_bytes = MAX_BLOB_BYTES as u64;
    if obj_type == "blob" {
        let bytes = run_git(git_dir, &["cat-file", "blob", git_oid], max_blob_bytes)?;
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
        let record_count = ls_tree.split(|b| *b == 0).filter(|r| !r.is_empty()).count();
        if record_count > MAX_TREE_ENTRIES {
            return Err(VcsStoreError::Model(VcsModelError::PayloadTooLarge {
                kind: "cob_tree_entries".to_string(),
                actual: record_count,
                max: MAX_TREE_ENTRIES,
            }));
        }
        let mut entries_vec: Vec<(String, serde_json::Value)> = Vec::with_capacity(record_count);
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
            let blob_bytes = run_git(git_dir, &["cat-file", "blob", entry_oid], max_blob_bytes)?;
            let blob_digest = store.put_blob(&blob_bytes)?;
            if seen_blobs.insert(blob_digest.clone()) {
                *blobs_imported = blobs_imported.saturating_add(1);
            }
            let parsed_json = String::from_utf8(blob_bytes.clone())
                .ok()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
            entries_vec.push((
                path,
                serde_json::json!({
                    "blob_digest": blob_digest,
                    "size_bytes": blob_bytes.len(),
                    "json": parsed_json,
                }),
            ));
        }
        let entries_map: BTreeMap<String, serde_json::Value> = entries_vec.into_iter().collect();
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
