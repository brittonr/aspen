//! Persistent capability-rooted disk-backed content-addressed BLAKE3 / `iroh-blobs` store.
//!
//! All paths are confined to a [`crate::blocks::CapabilityChunkRoot`] (`cap-std` directory handle),
//! every blob reference must be canonical `blake3:<64-lowercase-hex>`, payload sizes are strictly
//! bounded, and both writes and reads verify constant-time BLAKE3 digests, rejecting digest
//! mismatches, truncated reads, path traversal, and symlink escapes fail-closed.

use std::io::Read;

use cap_fs_ext::OpenOptionsFollowExt;

/// Default maximum payload size (16 MiB) for one blob in [`PersistentBlobStore`].
pub const DEFAULT_MAX_BLOB_BYTES: usize = 16 * 1024 * 1024;

const _: () = assert!(DEFAULT_MAX_BLOB_BYTES > 0);
const _: () = assert!(DEFAULT_MAX_BLOB_BYTES <= crate::blocks::limits::MAX_CHUNK_STORE_OBJECT_BYTES);

/// Result of writing a verified blob into [`PersistentBlobStore`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobPutOutcome {
    pub blob_ref: String,
    pub iroh_hash: iroh_blobs::Hash,
    pub byte_len: u64,
    pub deduplicated: bool,
}

/// Strictly validate a canonical `blake3:<64-lowercase-hex>` blob reference and decode its
/// 32-byte digest. Rejects path traversal (`..`, `/`, `\`), NUL bytes, uppercase hex, and
/// malformed lengths fail-closed.
pub fn validate_blob_ref(blob_ref: &str) -> crate::failures::Result<[u8; blake3::OUT_LEN]> {
    if blob_ref.contains('/') || blob_ref.contains('\\') || blob_ref.contains("..") || blob_ref.contains('\0') {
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

/// Persistent disk-backed content-addressed BLAKE3 blob store rooted at a
/// [`crate::blocks::CapabilityChunkRoot`].
#[derive(Debug)]
pub struct PersistentBlobStore {
    root: crate::blocks::CapabilityChunkRoot,
    max_blob_bytes: usize,
}

impl PersistentBlobStore {
    /// Open or initialize a persistent blob store at `root_path` with [`DEFAULT_MAX_BLOB_BYTES`].
    pub fn open(root_path: &std::path::Path) -> crate::failures::Result<Self> {
        Self::open_with_max_bytes(root_path, DEFAULT_MAX_BLOB_BYTES)
    }

    /// Open or initialize a persistent blob store at `root_path` with an explicit byte bound.
    pub fn open_with_max_bytes(root_path: &std::path::Path, max_blob_bytes: usize) -> crate::failures::Result<Self> {
        let root = crate::blocks::open_capability_chunk_root(root_path)?;
        Self::from_root(root, max_blob_bytes)
    }

    /// Wrap an already-opened capability chunk root with an explicit per-blob byte bound.
    pub fn from_root(root: crate::blocks::CapabilityChunkRoot, max_blob_bytes: usize) -> crate::failures::Result<Self> {
        if max_blob_bytes == 0 || max_blob_bytes > crate::blocks::limits::MAX_CHUNK_STORE_OBJECT_BYTES {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "persistent blob store max_blob_bytes must be within 1..={}",
                crate::blocks::limits::MAX_CHUNK_STORE_OBJECT_BYTES
            )));
        }
        let blobs_dir = crate::blocks::layout::path("blobs")?;
        if let Some(kind) = root.root().entry_kind_optional(&blobs_dir)?
            && kind != crate::local_store::MemberKind::Directory
        {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "persistent blob store 'blobs' entry must be a real directory, got {kind:?}"
            )));
        }
        crate::blocks::layout::ensure_iroh_dirs(&root)?;
        Ok(Self { root, max_blob_bytes })
    }

    /// Maximum allowed single-blob payload size in bytes.
    #[must_use]
    pub const fn max_blob_bytes(&self) -> usize {
        self.max_blob_bytes
    }

    /// Underlying capability-rooted directory handle.
    #[must_use]
    pub const fn capability_root(&self) -> &crate::blocks::CapabilityChunkRoot {
        &self.root
    }

    /// Store `bytes` durably under its BLAKE3 content address, failing closed on empty/oversized
    /// payloads, expected digest mismatch, symlink escape, or pre-existing on-disk corruption.
    pub fn put_verified(&self, expected_ref: Option<&str>, bytes: &[u8]) -> crate::failures::Result<BlobPutOutcome> {
        if bytes.is_empty() {
            return Err(crate::failures::Failure::invalid_harness("persistent blob payload must not be empty"));
        }
        if bytes.len() > self.max_blob_bytes {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "persistent blob payload length {} exceeds bound {}",
                bytes.len(),
                self.max_blob_bytes
            )));
        }
        let actual_hash = blake3::hash(bytes);
        let blob_ref = crate::codec::content_ref_from_blake3_hash(actual_hash);
        if let Some(expected) = expected_ref {
            let expected_digest = validate_blob_ref(expected)?;
            if actual_hash != blake3::Hash::from_bytes(expected_digest) {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "persistent blob write digest mismatch: expected {expected}, computed {blob_ref}"
                )));
            }
        }
        let blob_path = crate::blocks::layout::iroh_blob_path(&blob_ref)?;
        let max_u64 = u64::try_from(self.max_blob_bytes)
            .map_err(|_| crate::failures::Failure::invalid_harness("max_blob_bytes does not fit u64"))?;
        let byte_len = u64::try_from(bytes.len())
            .map_err(|_| crate::failures::Failure::invalid_harness("blob length does not fit u64"))?;

        match self.root.root().entry_kind_optional(&blob_path)? {
            None => {}
            Some(crate::local_store::MemberKind::File) => {
                // Pre-check existing file size BEFORE reading any bytes so an oversized file on
                // disk is rejected fail-closed without allocating it into RAM.
                let on_disk_len = self.root.root().regular_file_len(&blob_path)?.ok_or_else(|| {
                    crate::failures::Failure::invalid_harness(format!(
                        "existing persistent blob {blob_ref} is not a regular file"
                    ))
                })?;
                if on_disk_len > max_u64 {
                    return Err(crate::failures::Failure::invalid_harness(format!(
                        "existing persistent blob {blob_ref} length {on_disk_len} exceeds bound {max_u64}"
                    )));
                }
                if on_disk_len >= byte_len {
                    // Existing file is full-size (or larger than payload, so cannot be a torn
                    // prefix): verify through a bounded FollowSymlinks::No reader without
                    // unbounded read_to_end.
                    let existing = self.read_regular_file_bounded(&blob_path, &blob_ref, None)?;
                    if existing.len() as u64 != byte_len || blake3::hash(&existing) != actual_hash {
                        return Err(crate::failures::Failure::invalid_harness(format!(
                            "existing persistent blob {blob_ref} failed BLAKE3 integrity verification"
                        )));
                    }
                    return Ok(BlobPutOutcome {
                        blob_ref,
                        iroh_hash: iroh_blobs::Hash::from_bytes(*actual_hash.as_bytes()),
                        byte_len,
                        deduplicated: true,
                    });
                }
                // Existing file is strictly shorter than `bytes` (which is <= max_blob_bytes):
                // fall through to `publish_content_member` to repair a torn prefix or fail closed.
            }
            Some(kind) => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "persistent blob target {blob_ref} must be a regular file, got {kind:?}"
                )));
            }
        }

        let expected_for_verify = actual_hash;
        let member = self.root.root().publish_content_member(&blob_path, bytes, |existing| {
            if existing.len() > self.max_blob_bytes {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "existing persistent blob {blob_ref} exceeds byte bound"
                )));
            }
            if blake3::hash(existing) != expected_for_verify {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "existing persistent blob {blob_ref} failed BLAKE3 integrity verification"
                )));
            }
            Ok(())
        })?;

        let deduplicated = matches!(member, crate::local_store::ContentMember::Existing);
        Ok(BlobPutOutcome {
            blob_ref,
            iroh_hash: iroh_blobs::Hash::from_bytes(*actual_hash.as_bytes()),
            byte_len,
            deduplicated,
        })
    }

    /// Read and strictly BLAKE3-verify one persisted blob. Fails closed on path traversal,
    /// missing file, symlink escape, oversized file, truncated/mismatched length, or bit-rot.
    pub fn get_verified(&self, blob_ref: &str, expected_len: Option<u64>) -> crate::failures::Result<Vec<u8>> {
        let expected_digest = validate_blob_ref(blob_ref)?;
        let blob_path = crate::blocks::layout::iroh_blob_path(blob_ref)?;
        match self.root.root().entry_kind_optional(&blob_path)? {
            None => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "persistent blob not found: {blob_ref}"
                )));
            }
            Some(crate::local_store::MemberKind::File) => {}
            Some(other) => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "persistent blob {blob_ref} must be a regular file, got {other:?}"
                )));
            }
        }

        let bytes = self.read_regular_file_bounded(&blob_path, blob_ref, expected_len)?;
        let actual_hash = blake3::hash(&bytes);
        if actual_hash != blake3::Hash::from_bytes(expected_digest) {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "persistent blob {blob_ref} failed BLAKE3 integrity verification on read (got {})",
                crate::codec::content_ref_from_blake3_hash(actual_hash)
            )));
        }
        Ok(bytes)
    }

    /// Open `blob_path` with `FollowSymlinks::No` under the capability root and read through a
    /// bounded `Read::take(max_blob_bytes + 1)` stream, eliminating TOCTOU and unbounded reads.
    fn read_regular_file_bounded(
        &self,
        blob_path: &crate::local_store::Locator,
        blob_ref: &str,
        expected_len: Option<u64>,
    ) -> crate::failures::Result<Vec<u8>> {
        let max_u64 = u64::try_from(self.max_blob_bytes)
            .map_err(|_| crate::failures::Failure::invalid_harness("max_blob_bytes does not fit u64"))?;
        let dir = self.root.root().try_clone_dir()?;
        let mut options = cap_std::fs::OpenOptions::new();
        options.read(true).follow(cap_fs_ext::FollowSymlinks::No);
        let file = dir.open_with(blob_path.as_path(), &options).map_err(|error| {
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
        let on_disk_len = metadata.len();
        if on_disk_len == 0 || on_disk_len > max_u64 {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "persistent blob {blob_ref} on-disk length {on_disk_len} outside bound 1..={max_u64}"
            )));
        }
        if let Some(exp) = expected_len
            && on_disk_len != exp
        {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "persistent blob {blob_ref} truncated or length mismatch: on-disk {on_disk_len}, expected {exp}"
            )));
        }
        let capacity = usize::try_from(on_disk_len.min(max_u64)).unwrap_or(0);
        let mut bytes = Vec::with_capacity(capacity);
        let mut bounded = file.take(max_u64.saturating_add(1));
        bounded.read_to_end(&mut bytes).map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("read persistent blob {blob_ref}: {error}"))
        })?;
        if bytes.len() > self.max_blob_bytes {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "persistent blob {blob_ref} grew beyond bound {} during read",
                self.max_blob_bytes
            )));
        }
        let actual_len = u64::try_from(bytes.len())
            .map_err(|_| crate::failures::Failure::invalid_harness("read blob length does not fit u64"))?;
        if actual_len == 0 || actual_len != on_disk_len {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "persistent blob {blob_ref} truncated read: read {actual_len} bytes, expected {on_disk_len}"
            )));
        }
        if let Some(exp) = expected_len
            && actual_len != exp
        {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "persistent blob {blob_ref} length mismatch: read {actual_len}, expected {exp}"
            )));
        }
        Ok(bytes)
    }

    /// Return `Ok(true)` if `blob_ref` exists on disk AND passes full BLAKE3 integrity checks,
    /// `Ok(false)` if absent, or `Err` if `blob_ref` is invalid or the on-disk file is
    /// corrupted/symlinked.
    pub fn contains_verified(&self, blob_ref: &str) -> crate::failures::Result<bool> {
        let _digest = validate_blob_ref(blob_ref)?;
        let blob_path = crate::blocks::layout::iroh_blob_path(blob_ref)?;
        match self.root.root().entry_kind_optional(&blob_path)? {
            None => Ok(false),
            Some(crate::local_store::MemberKind::File) => {
                let _bytes = self.get_verified(blob_ref, None)?;
                Ok(true)
            }
            Some(other) => Err(crate::failures::Failure::invalid_harness(format!(
                "persistent blob {blob_ref} must be a regular file, got {other:?}"
            ))),
        }
    }

    /// Return all canonical blob references present in `blobs/`, failing closed if any entry is a
    /// symlink or non-regular file.
    pub fn list_blob_refs(&self) -> crate::failures::Result<Vec<String>> {
        let blobs_dir = crate::blocks::layout::path("blobs")?;
        let mut refs = crate::blocks::layout::refs_from_dir(&self.root, &blobs_dir)?;
        refs.sort();
        Ok(refs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persistent_blob_store_round_trips_deduplicates_and_survives_reopen() {
        let dir = tempfile::tempdir().expect("tempdir");
        let payload = b"persistent-capability-rooted-iroh-blob-payload".to_vec();
        let expected_ref = crate::codec::content_ref_from_bytes(&payload);

        {
            let store = PersistentBlobStore::open(dir.path()).expect("open store");
            let first = store.put_verified(Some(&expected_ref), &payload).expect("put verified");
            assert_eq!(first.blob_ref, expected_ref);
            assert_eq!(first.byte_len, payload.len() as u64);
            assert!(!first.deduplicated);
            assert_eq!(ref_from_iroh_hash(first.iroh_hash), expected_ref);
            assert_eq!(iroh_hash_from_ref(&expected_ref).expect("iroh hash"), first.iroh_hash);

            let dup = store.put_verified(Some(&expected_ref), &payload).expect("dedup put");
            assert!(dup.deduplicated, "identical verified blob must deduplicate");
        }

        // Reopen from disk and verify readback + listing.
        let reopened = PersistentBlobStore::open(dir.path()).expect("reopen store");
        assert!(reopened.contains_verified(&expected_ref).expect("contains verified"));
        let read_back = reopened.get_verified(&expected_ref, Some(payload.len() as u64)).expect("get verified");
        assert_eq!(read_back, payload);
        assert_eq!(reopened.list_blob_refs().expect("list"), vec![expected_ref]);
    }

    #[test]
    fn persistent_blob_store_rejects_corruption_truncation_oversize_traversal_and_symlinks() {
        let dir = tempfile::tempdir().expect("tempdir");
        let store = PersistentBlobStore::open_with_max_bytes(dir.path(), 64).expect("open bounded store");

        // 1. Reject empty & oversized payloads on write.
        assert!(store.put_verified(None, b"").is_err(), "empty blob must fail closed");
        assert!(store.put_verified(None, &[0xAA; 65]).is_err(), "oversized blob must fail closed");

        // 2. Reject digest mismatch on write.
        let good = b"good-blob-bytes";
        let wrong_ref = crate::codec::content_ref_from_bytes(b"other-blob-bytes");
        assert!(store.put_verified(Some(&wrong_ref), good).is_err(), "BLAKE3 mismatch on write must fail closed");

        // 3. Reject path traversal & malformed refs on read/write.
        for bad_ref in [
            "../etc/passwd",
            "blake3:../escape",
            "blake3:00/11",
            "blake3:NOTHEX",
            "blake3:deadbeef",
            "sha256:0000000000000000000000000000000000000000000000000000000000000000",
        ] {
            assert!(store.get_verified(bad_ref, None).is_err(), "bad ref must fail closed: {bad_ref}");
            assert!(store.put_verified(Some(bad_ref), good).is_err(), "bad ref write must fail closed: {bad_ref}");
        }

        // 4. Reject corrupted & truncated reads on disk.
        let put = store.put_verified(None, good).expect("put good");
        let hex_part = put.blob_ref.strip_prefix("blake3:").expect("hex");
        let disk_file = dir.path().join("blobs").join(format!("blake3_{hex_part}.bin"));

        // Truncate on disk.
        std::fs::write(&disk_file, &good[..4]).expect("truncate on disk");
        assert!(
            store.get_verified(&put.blob_ref, Some(good.len() as u64)).is_err(),
            "truncated read must fail closed"
        );
        assert!(store.get_verified(&put.blob_ref, None).is_err(), "truncated digest must fail closed");

        // Corrupt same-length bytes on disk: both get_verified AND put_verified must fail closed!
        let mut flipped = good.to_vec();
        flipped[0] ^= 0xFF;
        std::fs::write(&disk_file, &flipped).expect("corrupt on disk");
        assert!(
            store.get_verified(&put.blob_ref, Some(good.len() as u64)).is_err(),
            "bit-flipped blob must fail closed on read"
        );
        assert!(
            store.put_verified(Some(&put.blob_ref), good).is_err(),
            "bit-flipped on-disk blob must fail closed on put_verified"
        );
        assert!(store.contains_verified(&put.blob_ref).is_err(), "contains_verified must fail closed on corruption");

        // Oversized file planted on disk (> max_blob_bytes=64): BOTH get_verified and put_verified
        // must fail closed before reading/allocating the oversized file into RAM!
        std::fs::write(&disk_file, vec![0xEE; 128]).expect("write oversized file on disk");
        assert!(
            store.get_verified(&put.blob_ref, None).is_err(),
            "oversized on-disk blob must fail closed on get_verified"
        );
        assert!(
            store.put_verified(Some(&put.blob_ref), good).is_err(),
            "oversized on-disk blob must fail closed on put_verified without loading into RAM"
        );
        assert!(
            store.contains_verified(&put.blob_ref).is_err(),
            "oversized on-disk blob must fail closed on contains_verified"
        );

        // 5. Reject symlink escape on Unix.
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().expect("outside dir");
            let secret_file = outside.path().join("secret.txt");
            std::fs::write(&secret_file, b"outside-secret").expect("write secret");
            let sym_ref = crate::codec::content_ref_from_bytes(b"outside-secret");
            let sym_hex = sym_ref.strip_prefix("blake3:").expect("hex");
            let sym_path = dir.path().join("blobs").join(format!("blake3_{sym_hex}.bin"));
            std::os::unix::fs::symlink(&secret_file, &sym_path).expect("create symlink");
            assert!(store.get_verified(&sym_ref, None).is_err(), "symlink escape on read must fail closed");
            assert!(store.contains_verified(&sym_ref).is_err(), "symlink escape on contains must fail closed");
            assert!(
                store.put_verified(Some(&sym_ref), b"outside-secret").is_err(),
                "symlink escape on write must fail closed"
            );
            assert!(store.list_blob_refs().is_err(), "list_blob_refs must fail closed on symlink entry");
        }
    }
}
