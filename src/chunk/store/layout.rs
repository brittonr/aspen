//! On-disk layout of a chunk root: directories, content-addressed file names, and immutable writes.

pub(super) fn path(path: &str) -> crate::failures::Result<crate::local_store::Locator> {
    crate::local_store::Locator::parse(path)
}

pub(super) fn ensure_iroh_dirs(root: &crate::blocks::CapabilityChunkRoot) -> crate::failures::Result<()> {
    root.root().create_dir_all(&path("blobs")?)?;
    root.root().create_dir_all(&path("tickets")?)
}

pub(super) fn ensure_dirs(root: &crate::blocks::CapabilityChunkRoot) -> crate::failures::Result<()> {
    root.root().create_dir_all(&path("chunks")?)?;
    root.root().create_dir_all(&path("manifests")?)?;
    root.root().create_dir_all(&path("metadata")?)?;
    root.root().create_dir_all(&path("pins/manifests")?)?;
    root.root().create_dir_all(&path("pins/chunks")?)
}

pub(super) fn chunk_path(chunk_ref: &str) -> crate::failures::Result<crate::local_store::Locator> {
    path("chunks")?.join(&filename_for_ref(chunk_ref)?)
}

pub(super) fn iroh_blob_path(blob_ref: &str) -> crate::failures::Result<crate::local_store::Locator> {
    path("blobs")?.join(&filename_for_ref(blob_ref)?)
}

pub(super) fn iroh_ticket_path(manifest_ref: &str) -> crate::failures::Result<crate::local_store::Locator> {
    path("tickets")?.join(&filename_for_ref(manifest_ref)?)
}

pub(super) fn manifest_path(manifest_ref: &str) -> crate::failures::Result<crate::local_store::Locator> {
    path("manifests")?.join(&filename_for_ref(manifest_ref)?)
}

pub(super) fn metadata_path(metadata_ref: &str) -> crate::failures::Result<crate::local_store::Locator> {
    path("metadata")?.join(&filename_for_ref(metadata_ref)?)
}

pub(super) fn manifest_pin_path(manifest_ref: &str) -> crate::failures::Result<crate::local_store::Locator> {
    path("pins/manifests")?.join(&filename_for_ref(manifest_ref)?)
}

pub(super) fn chunk_pin_path(chunk_ref: &str) -> crate::failures::Result<crate::local_store::Locator> {
    path("pins/chunks")?.join(&filename_for_ref(chunk_ref)?)
}

pub(super) fn filename_for_ref(reference: &str) -> crate::failures::Result<String> {
    let hex = crate::codec::content_ref_hex(reference).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("unsupported chunk-store ref {reference}: {error}"))
    })?;
    Ok(format!("blake3_{hex}.bin"))
}

// r[impl molten.runtime_spine.canonical_content_refs.filename_readback]
fn ref_from_filename(filename: &str) -> Option<String> {
    let hex = filename.strip_prefix("blake3_").and_then(|value| value.strip_suffix(".bin"))?;
    crate::codec::content_ref_from_hex(hex).ok()
}

pub(super) fn refs_from_dir(
    root: &crate::blocks::CapabilityChunkRoot,
    dir: &crate::local_store::Locator,
) -> crate::failures::Result<Vec<String>> {
    if !root.root().try_exists(dir)? {
        return Ok(Vec::new());
    }
    let mut refs = Vec::new();
    for entry in root.root().list_entries(dir)? {
        if entry.kind != crate::local_store::MemberKind::File {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "chunk store directory entry {} must be a regular file, got {:?}",
                entry.path.display(),
                entry.kind
            )));
        }
        if let Some(reference) = ref_from_filename(&entry.name) {
            crate::bounded::push(
                &mut refs,
                reference,
                crate::blocks::tree::limits::MAX_CHUNK_STORE_REFS,
                "chunk store refs from directory",
            )?;
        }
    }
    debug_assert!(refs.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_REFS);
    debug_assert!(refs.iter().all(|reference| !reference.is_empty()));
    Ok(refs)
}

pub(super) fn pinned_refs(
    root: &crate::blocks::CapabilityChunkRoot,
    dir: &crate::local_store::Locator,
) -> crate::failures::Result<Vec<String>> {
    if !root.root().try_exists(dir)? {
        return Ok(Vec::new());
    }
    let mut refs = Vec::new();
    for entry in root.root().list_entries(dir)? {
        if entry.kind != crate::local_store::MemberKind::File {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "chunk pin entry {} must be a regular file, got {:?}",
                entry.path.display(),
                entry.kind
            )));
        }
        crate::bounded::push(
            &mut refs,
            root.root().read_to_string(&entry.path)?,
            crate::blocks::tree::limits::MAX_CHUNK_STORE_REFS,
            "chunk store pinned refs",
        )?;
    }
    refs.sort();
    debug_assert!(refs.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_REFS);
    debug_assert!(refs.windows(2).all(|pair| pair[0] <= pair[1]));
    Ok(refs)
}

/// One immutable content-addressed member of a chunk root, and the chunk-store root whose receipt
/// index records a torn-member repair of it.
pub(super) struct ImmutableWrite<'a> {
    pub(super) root: &'a crate::blocks::CapabilityChunkRoot,
    pub(super) receipt_root: &'a crate::blocks::CapabilityChunkRoot,
    pub(super) path: &'a crate::local_store::Locator,
    pub(super) bytes: &'a [u8],
    pub(super) expected_ref: &'a str,
}

/// Stores a Preserves member: a new member is published whole, a torn one is repaired and
/// receipted, and any other existing bytes must parse to `expected_ref`.
pub(super) fn write_immutable_bytes(
    write: &ImmutableWrite<'_>,
    parser: fn(&[u8]) -> crate::failures::Result<preserves::IOValue>,
) -> crate::failures::Result<crate::local_store::ContentMember> {
    store_member(write, |existing| {
        let existing_ref = crate::codec::canonical_hash(&parser(existing)?)?;
        if existing_ref != write.expected_ref {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "immutable content path for {} contains corrupted bytes hashing to {existing_ref}",
                write.expected_ref
            )));
        }
        Ok(())
    })
}

/// Stores a raw blob member under the same rules, verifying existing bytes by their blob hash.
pub(super) fn write_immutable_blob(
    write: &ImmutableWrite<'_>,
) -> crate::failures::Result<crate::local_store::ContentMember> {
    store_member(write, |existing| {
        let existing_ref = crate::blocks::tree::integrity::hash_blob_bytes(existing);
        if existing_ref != write.expected_ref {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "immutable blob path for {} contains corrupted bytes hashing to {existing_ref}",
                write.expected_ref
            )));
        }
        Ok(())
    })
}

/// Publishes `write` through a synchronized stage when absent; replaces an existing proper prefix
/// of its bytes (a torn write) and records a `torn-member-repair` receipt in `receipt_root`;
/// otherwise checks the existing bytes with `verify`.
// r[impl molten.chunk_store.torn_member_repair]
pub(super) fn store_member(
    write: &ImmutableWrite<'_>,
    verify: impl FnOnce(&[u8]) -> crate::failures::Result<()>,
) -> crate::failures::Result<crate::local_store::ContentMember> {
    let member = write.root.root().publish_content_member(write.path, write.bytes, verify)?;
    if let crate::local_store::ContentMember::RepairedTorn { torn_len } = member {
        crate::blocks::tree::registry::receipt(write.receipt_root, &torn_repair_receipt_value(write, torn_len))?;
    }
    Ok(member)
}

/// Whether a sync or fetch must copy `chunk` into `root`: it is absent, or it is a regular file
/// shorter than the chunk, which only a torn write leaves. The copy goes through [`store_member`],
/// which repairs a true prefix and denies any other bytes; everything else is verified in place.
// r[impl molten.chunk_store.torn_member_repair]
pub(super) fn needs_chunk_copy(
    root: &crate::blocks::CapabilityChunkRoot,
    chunk: &crate::blocks::ChunkRef,
) -> crate::failures::Result<bool> {
    let path = chunk_path(&chunk.chunk_ref)?;
    if !root.root().try_exists(&path)? {
        return Ok(true);
    }
    Ok(root.root().regular_file_len(&path)?.is_some_and(|len| len < chunk.length_bytes))
}

fn torn_repair_receipt_value(write: &ImmutableWrite<'_>, torn_len: u64) -> preserves::IOValue {
    crate::blocks::tree::wire::outcome::receipt_value(crate::blocks::tree::wire::outcome::ChunkReceiptValueInput {
        operation: "torn-member-repair",
        decision: "pass",
        manifest_ref: None,
        chunk_refs: &[],
        checks: vec![("torn-prefix-detected", "pass"), ("synchronized-replacement", "pass")],
        details: vec![
            crate::codec::record("member", vec![crate::codec::string(write.expected_ref)]),
            crate::codec::record("path", vec![crate::codec::string(write.path.display())]),
            crate::codec::record("torn-length", vec![crate::codec::u64_value(torn_len)]),
            crate::codec::record("expected-length", vec![crate::codec::u64_value(write.bytes.len() as u64)]),
        ],
    })
}

#[cfg(test)]
#[path = "layout/tests/repair.rs"]
mod tests;
