//! Bounded disk access and canonical reference validation for [`super::PersistentBlobStore`].

use std::io::Read;

use cap_fs_ext::OpenOptionsFollowExt;

/// Strictly validate a canonical `blake3:<64-lowercase-hex>` blob reference and decode its
/// 32-byte digest. Rejects path traversal (`..`, `/`, `\`), NUL bytes, uppercase hex, and
/// malformed lengths fail-closed.
pub fn validate_blob_ref(blob_ref: &str) -> crate::failures::Result<[u8; blake3::OUT_LEN]> {
    let has_separator = blob_ref.contains('/') || blob_ref.contains('\\');
    let has_forbidden = blob_ref.contains("..") || blob_ref.contains('\0');
    if has_separator || has_forbidden {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "blob ref contains forbidden path traversal or separator characters: {blob_ref}"
        )));
    }
    let hex_str = crate::codec::content_ref_hex(blob_ref).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("invalid canonical blob ref {blob_ref}: {error}"))
    })?;
    let decoded = hex::decode(hex_str).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("invalid hex digest in blob ref {blob_ref}: {error}"))
    })?;
    let digest: [u8; blake3::OUT_LEN] = decoded.try_into().map_err(|_| {
        crate::failures::Failure::invalid_harness(format!("blob ref digest must be 32 bytes: {blob_ref}"))
    })?;
    Ok(digest)
}

/// Convert a canonical `blake3:<hex>` reference into an [`iroh_blobs::Hash`].
pub fn iroh_hash_from_ref(blob_ref: &str) -> crate::failures::Result<iroh_blobs::Hash> {
    let digest = validate_blob_ref(blob_ref)?;
    Ok(iroh_blobs::Hash::from_bytes(digest))
}

/// Format an [`iroh_blobs::Hash`] as a canonical `blake3:<64-lowercase-hex>` content reference.
#[must_use]
pub fn ref_from_iroh_hash(hash: iroh_blobs::Hash) -> String {
    format!("blake3:{}", hex::encode(hash.as_bytes()))
}

pub(super) struct BoundedReadSpec<'a> {
    pub(super) root: &'a crate::blocks::CapabilityChunkRoot,
    pub(super) max_blob_bytes: u64,
    pub(super) blob_path: &'a crate::local_store::Locator,
    pub(super) blob_ref: &'a str,
    pub(super) expected_len: Option<u64>,
}

/// Open `blob_path` with `FollowSymlinks::No` under the capability root and read through a
/// bounded `Read::take(max_blob_bytes + 1)` stream, eliminating TOCTOU and unbounded reads.
pub(super) fn read_regular_file_bounded(spec: &BoundedReadSpec<'_>) -> crate::failures::Result<Vec<u8>> {
    let max_u64 = spec.max_blob_bytes;
    let blob_ref = spec.blob_ref;
    let dir = spec.root.root().try_clone_dir()?;
    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true).follow(cap_fs_ext::FollowSymlinks::No);
    let file = dir.open_with(spec.blob_path.as_path(), &options).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("open persistent blob {blob_ref}: {error}"))
    })?;
    let metadata = file.metadata().map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("stat persistent blob {blob_ref}: {error}"))
    })?;
    if !metadata.is_file() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "persistent blob {blob_ref} is not a regular file"
        )));
    }
    let on_disk_len = validate_on_disk_len(metadata.len(), spec)?;
    let capacity_bytes = usize::try_from(on_disk_len).map_err(|_| {
        crate::failures::Failure::invalid_harness(format!(
            "persistent blob {blob_ref} length {on_disk_len} does not fit usize"
        ))
    })?;
    let mut bytes = Vec::with_capacity(capacity_bytes);
    let mut bounded = file.take(max_u64.saturating_add(1));
    bounded.read_to_end(&mut bytes).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("read persistent blob {blob_ref}: {error}"))
    })?;
    validate_read_len(bytes.len(), on_disk_len, spec)?;
    debug_assert!(!bytes.is_empty());
    debug_assert!(u64::try_from(bytes.len()).is_ok_and(|len| len == on_disk_len));
    Ok(bytes)
}

fn validate_on_disk_len(on_disk_len: u64, spec: &BoundedReadSpec<'_>) -> crate::failures::Result<u64> {
    let max_u64 = spec.max_blob_bytes;
    let blob_ref = spec.blob_ref;
    if on_disk_len == 0 || on_disk_len > max_u64 {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "persistent blob {blob_ref} on-disk length {on_disk_len} outside bound 1..={max_u64}"
        )));
    }
    if let Some(exp) = spec.expected_len
        && on_disk_len != exp
    {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "persistent blob {blob_ref} truncated or length mismatch: on-disk {on_disk_len}, expected {exp}"
        )));
    }
    Ok(on_disk_len)
}

fn validate_read_len(read_len: usize, on_disk_len: u64, spec: &BoundedReadSpec<'_>) -> crate::failures::Result<()> {
    let max_u64 = spec.max_blob_bytes;
    let blob_ref = spec.blob_ref;
    let actual_len = u64::try_from(read_len)
        .map_err(|_| crate::failures::Failure::invalid_harness("read blob length does not fit u64"))?;
    if actual_len > max_u64 {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "persistent blob {blob_ref} grew beyond bound {max_u64} during read"
        )));
    }
    if actual_len == 0 || actual_len != on_disk_len {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "persistent blob {blob_ref} truncated read: read {actual_len} bytes, expected {on_disk_len}"
        )));
    }
    if let Some(exp) = spec.expected_len
        && actual_len != exp
    {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "persistent blob {blob_ref} length mismatch: read {actual_len}, expected {exp}"
        )));
    }
    debug_assert!(actual_len <= max_u64);
    debug_assert_eq!(actual_len, on_disk_len);
    Ok(())
}
