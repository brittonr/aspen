use super::*;

pub(super) fn collect_git_refs(
    resolved_git_dir: &std::path::Path,
) -> Result<(Vec<GitRefEntry>, Vec<GitRefEntry>), crate::store::RepositoryStoreError> {
    let refs_raw = super::super::process::run_git(
        resolved_git_dir,
        &[
            "for-each-ref",
            "--format=%(refname)%00%(objecttype)%00%(objectname)",
            "--",
            "refs/heads",
            "refs/tags",
            "refs/namespaces",
        ],
        super::super::process::MAX_GIT_META_BYTES,
    )?;

    let ref_line_count = refs_raw.split(|b| *b == b'\n').filter(|l| !l.is_empty()).count();
    if ref_line_count > MAX_IMPORT_REFS {
        return Err(crate::store::RepositoryStoreError::Model(molten_vcs_core::ModelError::PayloadTooLarge {
            kind: "git_import_refs".to_string(),
            actual: ref_line_count,
            max: MAX_IMPORT_REFS,
        }));
    }
    let mut standard_refs = Vec::with_capacity(ref_line_count);
    let mut cob_refs = Vec::with_capacity(ref_line_count);

    for line in refs_raw.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
        let mut parts = line.split(|b| *b == 0);
        let (Some(ref_b), Some(type_b), Some(oid_b)) = (parts.next(), parts.next(), parts.next()) else {
            return Err(crate::store::RepositoryStoreError::InvalidData {
                context: "git for-each-ref".to_string(),
                message: "malformed for-each-ref record".to_string(),
            });
        };
        let ref_name = utf8_field(ref_b, "git ref name utf8")?;
        let obj_type = utf8_field(type_b, "git object type utf8")?;
        let git_oid = utf8_field(oid_b, "git oid utf8")?;
        molten_vcs_core::validate_ref_name(&ref_name)?;
        molten_vcs_core::validate_git_oid(&git_oid)?;
        let entry = GitRefEntry {
            ref_name,
            obj_type,
            git_oid,
        };
        if super::super::collab::parse_radicle_cob_ref(&entry.ref_name).is_some() {
            cob_refs.push(entry);
        } else if entry.ref_name.starts_with("refs/heads/") || entry.ref_name.starts_with("refs/tags/") {
            standard_refs.push(entry);
        }
    }
    debug_assert!(ref_line_count <= MAX_IMPORT_REFS);
    debug_assert!(standard_refs.len().saturating_add(cob_refs.len()) <= ref_line_count);
    Ok((standard_refs, cob_refs))
}

/// Batch imports multiple `(repo_name, git_dir)` repositories and emits
/// [`super::super::receipts::FleetMigrationReceiptV1`].
pub fn migrate_fleet(
    repos: &[(String, std::path::PathBuf)],
    store: &mut crate::store::AspenRepositoryStore,
) -> Result<super::super::receipts::FleetMigrationReceiptV1, crate::store::RepositoryStoreError> {
    let mut receipts = Vec::with_capacity(repos.len());
    let (mut total_commits, mut total_blobs, mut total_refs, mut total_cobs) = (0u64, 0u64, 0u64, 0u64);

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
    hasher.update(super::super::receipts::FLEET_RECEIPT_DOMAIN);
    hasher.update(&(receipts.len() as u64).to_le_bytes());
    for receipt in &receipts {
        hasher.update(receipt.receipt_digest.as_str().as_bytes());
    }
    hasher.update(final_state_digest.as_str().as_bytes());
    let receipt_digest = molten_vcs_core::ContentDigest::parse(hasher.finalize().to_hex().as_str())?;
    debug_assert_eq!(receipts.len(), repos.len());
    debug_assert!(!receipt_digest.as_str().is_empty());

    Ok(super::super::receipts::FleetMigrationReceiptV1 {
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
