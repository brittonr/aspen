//! Persistent capability-rooted disk-backed content-addressed BLAKE3 / `iroh-blobs` store.
//!
//! All paths are confined to a [`crate::blocks::CapabilityChunkRoot`] (`cap-std` directory handle),
//! every blob reference must be canonical `blake3:<64-lowercase-hex>`, payload sizes are strictly
//! bounded, and both writes and reads verify constant-time BLAKE3 digests, rejecting digest
//! mismatches, truncated reads, path traversal, and symlink escapes fail-closed.

#[path = "../depot/access.rs"]
mod access;

pub use self::access::iroh_hash_from_ref;
pub use self::access::ref_from_iroh_hash;
pub use self::access::validate_blob_ref;

/// Default maximum payload size (16 MiB) for one blob in [`PersistentBlobStore`].
pub const DEFAULT_MAX_BLOB_BYTES: usize = 16 * 1024 * 1024;

const _: () = assert!(DEFAULT_MAX_BLOB_BYTES > 0);
const _: () = assert!(DEFAULT_MAX_BLOB_BYTES <= crate::blocks::tree::limits::MAX_CHUNK_STORE_OBJECT_BYTES);

/// Result of writing a verified blob into [`PersistentBlobStore`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobPutOutcome {
    pub blob_ref: String,
    pub iroh_hash: iroh_blobs::Hash,
    pub byte_len: u64,
    pub deduplicated: bool,
}

/// Persistent disk-backed content-addressed BLAKE3 blob store rooted at a
/// [`crate::blocks::CapabilityChunkRoot`].
#[derive(Debug)]
pub struct PersistentBlobStore {
    root: crate::blocks::CapabilityChunkRoot,
    max_blob_bytes: u64,
}

impl PersistentBlobStore {
    /// Open or initialize a persistent blob store at `root_path` with [`DEFAULT_MAX_BLOB_BYTES`].
    pub fn open(root_path: &std::path::Path) -> crate::failures::Result<Self> {
        let max_blob_bytes = u64::try_from(DEFAULT_MAX_BLOB_BYTES)
            .map_err(|_| crate::failures::Failure::invalid_harness("DEFAULT_MAX_BLOB_BYTES does not fit u64"))?;
        Self::open_with_max_bytes(root_path, max_blob_bytes)
    }

    /// Open or initialize a persistent blob store at `root_path` with an explicit byte bound.
    pub fn open_with_max_bytes(root_path: &std::path::Path, max_blob_bytes: u64) -> crate::failures::Result<Self> {
        let root = crate::blocks::open_capability_chunk_root(root_path)?;
        Self::from_root(root, max_blob_bytes)
    }

    /// Wrap an already-opened capability chunk root with an explicit per-blob byte bound.
    pub fn from_root(root: crate::blocks::CapabilityChunkRoot, max_blob_bytes: u64) -> crate::failures::Result<Self> {
        let max_allowed = u64::try_from(crate::blocks::tree::limits::MAX_CHUNK_STORE_OBJECT_BYTES)
            .map_err(|_| crate::failures::Failure::invalid_harness("MAX_CHUNK_STORE_OBJECT_BYTES does not fit u64"))?;
        if max_blob_bytes == 0 || max_blob_bytes > max_allowed {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "persistent blob store max_blob_bytes must be within 1..={}",
                crate::blocks::tree::limits::MAX_CHUNK_STORE_OBJECT_BYTES
            )));
        }
        let blobs_dir = crate::blocks::tree::layout::path("blobs")?;
        if let Some(kind) = root.root().entry_kind_optional(&blobs_dir)?
            && kind != crate::local_store::MemberKind::Directory
        {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "persistent blob store 'blobs' entry must be a real directory, got {kind:?}"
            )));
        }
        crate::blocks::tree::layout::ensure_iroh_dirs(&root)?;
        debug_assert!(max_blob_bytes >= 1);
        debug_assert!(max_blob_bytes <= max_allowed);
        Ok(Self { root, max_blob_bytes })
    }

    /// Maximum allowed single-blob payload size in bytes.
    #[must_use]
    pub const fn max_blob_bytes(&self) -> u64 {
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
        let byte_len = u64::try_from(bytes.len())
            .map_err(|_| crate::failures::Failure::invalid_harness("blob length does not fit u64"))?;
        if byte_len > self.max_blob_bytes {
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
        let blob_path = crate::blocks::tree::layout::iroh_blob_path(&blob_ref)?;
        if let Some(outcome) = self.check_existing_blob(&blob_path, &blob_ref, actual_hash, byte_len)? {
            return Ok(outcome);
        }

        let expected_for_verify = actual_hash;
        let member = self.root.root().publish_content_member(&blob_path, bytes, |existing| {
            let existing_len = u64::try_from(existing.len())
                .map_err(|_| crate::failures::Failure::invalid_harness("existing blob length does not fit u64"))?;
            if existing_len > self.max_blob_bytes {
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

        let is_deduplicated = matches!(member, crate::local_store::ContentMember::Existing);
        debug_assert!(byte_len >= 1);
        debug_assert!(byte_len <= self.max_blob_bytes);
        Ok(BlobPutOutcome {
            blob_ref,
            iroh_hash: iroh_blobs::Hash::from_bytes(*actual_hash.as_bytes()),
            byte_len,
            deduplicated: is_deduplicated,
        })
    }

    fn check_existing_blob(
        &self,
        blob_path: &crate::local_store::Locator,
        blob_ref: &str,
        actual_hash: blake3::Hash,
        byte_len: u64,
    ) -> crate::failures::Result<Option<BlobPutOutcome>> {
        let max_u64 = self.max_blob_bytes;
        match self.root.root().entry_kind_optional(blob_path)? {
            None => Ok(None),
            Some(crate::local_store::MemberKind::File) => {
                let on_disk_len = self.root.root().regular_file_len(blob_path)?.ok_or_else(|| {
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
                    let existing = self.read_regular_file_bounded(blob_path, blob_ref, None)?;
                    if existing.len() as u64 != byte_len || blake3::hash(&existing) != actual_hash {
                        return Err(crate::failures::Failure::invalid_harness(format!(
                            "existing persistent blob {blob_ref} failed BLAKE3 integrity verification"
                        )));
                    }
                    debug_assert!(on_disk_len <= max_u64);
                    debug_assert_eq!(blake3::hash(&existing), actual_hash);
                    return Ok(Some(BlobPutOutcome {
                        blob_ref: blob_ref.to_owned(),
                        iroh_hash: iroh_blobs::Hash::from_bytes(*actual_hash.as_bytes()),
                        byte_len,
                        deduplicated: true,
                    }));
                }
                Ok(None)
            }
            Some(kind) => Err(crate::failures::Failure::invalid_harness(format!(
                "persistent blob target {blob_ref} must be a regular file, got {kind:?}"
            ))),
        }
    }

    /// Read and strictly BLAKE3-verify one persisted blob. Fails closed on path traversal,
    /// missing file, symlink escape, oversized file, truncated/mismatched length, or bit-rot.
    pub fn get_verified(&self, blob_ref: &str, expected_len: Option<u64>) -> crate::failures::Result<Vec<u8>> {
        let expected_digest = validate_blob_ref(blob_ref)?;
        let blob_path = crate::blocks::tree::layout::iroh_blob_path(blob_ref)?;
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
        debug_assert!(!bytes.is_empty());
        debug_assert_eq!(actual_hash, blake3::Hash::from_bytes(expected_digest));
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
        access::read_regular_file_bounded(&access::BoundedReadSpec {
            root: &self.root,
            max_blob_bytes: self.max_blob_bytes,
            blob_path,
            blob_ref,
            expected_len,
        })
    }

    /// Return `Ok(true)` if `blob_ref` exists on disk AND passes full BLAKE3 integrity checks,
    /// `Ok(false)` if absent, or `Err` if `blob_ref` is invalid or the on-disk file is
    /// corrupted/symlinked.
    pub fn contains_verified(&self, blob_ref: &str) -> crate::failures::Result<bool> {
        let _digest = validate_blob_ref(blob_ref)?;
        let blob_path = crate::blocks::tree::layout::iroh_blob_path(blob_ref)?;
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
        let blobs_dir = crate::blocks::tree::layout::path("blobs")?;
        let mut refs = crate::blocks::tree::layout::refs_from_dir(&self.root, &blobs_dir)?;
        refs.sort();
        Ok(refs)
    }
}
