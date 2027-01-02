//! [`AspenRepositoryStore`] lifecycle, BLAKE3 CAS blob storage, and status reporting.

use std::io::Write;

/// Maximum single blob size accepted by the store (64 MiB).
pub const MAX_BLOB_BYTES: usize = 64 * 1024 * 1024;
/// Maximum directory recursion/nesting depth permitted during repository/workspace traversal.
pub const MAX_TRAVERSAL_DEPTH: usize = 64;

static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Persistent BLAKE3 CAS + Redb-backed VCS store.
pub struct AspenRepositoryStore {
    pub(super) root_dir: std::path::PathBuf,
    pub(super) blobs_dir: std::path::PathBuf,
    pub(super) tmp_dir: std::path::PathBuf,
    pub(super) db: redb::Database,
    pub(super) state: molten_vcs_core::RepositoryStateMachine,
}

impl AspenRepositoryStore {
    /// Opens or initializes an [`AspenRepositoryStore`] at `root_dir`.
    pub fn open(root_dir: impl AsRef<std::path::Path>) -> Result<Self, super::fault::RepositoryStoreError> {
        let root_dir = root_dir.as_ref().to_path_buf();
        super::fs::ensure_dir_no_symlink(&root_dir)?;
        let blobs_dir = root_dir.join("blobs");
        super::fs::ensure_dir_no_symlink(&blobs_dir)?;
        let tmp_dir = blobs_dir.join(".tmp");
        super::fs::ensure_dir_no_symlink(&tmp_dir)?;

        let db_path = root_dir.join("vcs.redb");
        super::fs::reject_if_symlink(&db_path)?;
        let db = redb::Database::create(&db_path).map_err(|err| super::fault::RepositoryStoreError::Database {
            context: format!("open {}", db_path.display()),
            message: err.to_string(),
        })?;

        super::schema::initialize_tables(&db)?;
        let state = super::schema::load_state_snapshot(&db)?;
        debug_assert!(blobs_dir.is_dir());
        debug_assert!(tmp_dir.is_dir());

        Ok(Self {
            root_dir,
            blobs_dir,
            tmp_dir,
            db,
            state,
        })
    }

    /// Opens an existing [`AspenRepositoryStore`] strictly read-only without creating directories,
    /// creating `vcs.redb`, or starting any write transaction.
    pub fn open_read_only(root_dir: impl AsRef<std::path::Path>) -> Result<Self, super::fault::RepositoryStoreError> {
        let root_dir = root_dir.as_ref().to_path_buf();
        let root_meta = std::fs::symlink_metadata(&root_dir).map_err(|err| super::fault::RepositoryStoreError::Io {
            context: format!("stat store dir {}", root_dir.display()),
            message: err.to_string(),
        })?;
        if root_meta.file_type().is_symlink() || !root_meta.file_type().is_dir() {
            return Err(super::fault::RepositoryStoreError::SymlinkRejected {
                path: root_dir.display().to_string(),
            });
        }

        let blobs_dir = root_dir.join("blobs");
        super::fs::reject_if_symlink(&blobs_dir)?;
        let tmp_dir = blobs_dir.join(".tmp");
        super::fs::reject_if_symlink(&tmp_dir)?;

        let db_path = root_dir.join("vcs.redb");
        let db_meta = std::fs::symlink_metadata(&db_path).map_err(|err| super::fault::RepositoryStoreError::Io {
            context: format!("stat store database {}", db_path.display()),
            message: err.to_string(),
        })?;
        if db_meta.file_type().is_symlink() || !db_meta.file_type().is_file() {
            return Err(super::fault::RepositoryStoreError::SymlinkRejected {
                path: db_path.display().to_string(),
            });
        }

        let db = redb::Database::open(&db_path).map_err(|err| super::fault::RepositoryStoreError::Database {
            context: format!("open read-only {}", db_path.display()),
            message: err.to_string(),
        })?;
        let state = super::schema::load_state_snapshot(&db)?;
        debug_assert!(root_meta.file_type().is_dir());
        debug_assert!(db_meta.file_type().is_file());

        Ok(Self {
            root_dir,
            blobs_dir,
            tmp_dir,
            db,
            state,
        })
    }

    /// Returns the store root directory.
    #[must_use]
    pub fn root_dir(&self) -> &std::path::Path {
        &self.root_dir
    }

    /// Returns an immutable reference to the in-memory [`molten_vcs_core::RepositoryStateMachine`].
    #[must_use]
    pub const fn state(&self) -> &molten_vcs_core::RepositoryStateMachine {
        &self.state
    }

    /// Returns the path of a CAS blob file `blobs/<2-hex>/<64-hex>`.
    #[must_use]
    pub fn blob_path(&self, digest: &molten_vcs_core::ContentDigest) -> std::path::PathBuf {
        self.blobs_dir.join(digest.shard_prefix()).join(digest.as_str())
    }

    /// Stores `bytes` into the BLAKE3 CAS with atomic temp-file + rename and integrity
    /// verification.
    pub fn put_blob(&self, bytes: &[u8]) -> Result<molten_vcs_core::ContentDigest, super::fault::RepositoryStoreError> {
        if bytes.len() > MAX_BLOB_BYTES {
            return Err(super::fault::RepositoryStoreError::Model(molten_vcs_core::ModelError::PayloadTooLarge {
                kind: "blob".to_string(),
                actual: bytes.len(),
                max: MAX_BLOB_BYTES,
            }));
        }
        let digest = molten_vcs_core::ContentDigest::of_bytes(bytes);
        let shard_dir = self.blobs_dir.join(digest.shard_prefix());
        super::fs::ensure_dir_no_symlink(&shard_dir)?;

        let final_path = shard_dir.join(digest.as_str());
        let max_blob_bytes = MAX_BLOB_BYTES as u64;
        if std::fs::symlink_metadata(&final_path).is_ok() {
            // Verify existing on-disk blob integrity with bounded read before accepting dedup.
            let existing = super::fs::read_regular_file_bounded(&final_path, max_blob_bytes, "blob")?;
            let actual = molten_vcs_core::ContentDigest::of_bytes(&existing);
            if actual != digest {
                return Err(super::fault::RepositoryStoreError::IntegrityMismatch {
                    object_kind: "blob",
                    expected: digest,
                    actual,
                });
            }
            return Ok(digest);
        }

        let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp_name = format!("{}-{}-{seq}.tmp", digest.as_str(), std::process::id());
        let tmp_path = self.tmp_dir.join(tmp_name);
        super::fs::reject_if_symlink(&tmp_path)?;

        let write_result = write_and_publish_temp_blob(&tmp_path, &final_path, bytes, &digest, max_blob_bytes);

        if let Err(err) = write_result {
            if let Err(cleanup_err) = std::fs::remove_file(&tmp_path)
                && cleanup_err.kind() != std::io::ErrorKind::NotFound
            {
                return Err(super::fault::RepositoryStoreError::Io {
                    context: format!("{err}; failed to remove temp blob {}", tmp_path.display()),
                    message: cleanup_err.to_string(),
                });
            }
            return Err(err);
        }
        debug_assert!(bytes.len() <= MAX_BLOB_BYTES);
        debug_assert!(!digest.as_str().is_empty());
        Ok(digest)
    }

    /// Reads and BLAKE3-verifies a blob from the CAS. Fails closed on symlinks, oversized files,
    /// or corruption.
    pub fn get_blob(
        &self,
        digest: &molten_vcs_core::ContentDigest,
    ) -> Result<Vec<u8>, super::fault::RepositoryStoreError> {
        let shard_dir = self.blobs_dir.join(digest.shard_prefix());
        super::fs::reject_if_symlink(&shard_dir)?;
        let path = shard_dir.join(digest.as_str());
        if let Err(err) = std::fs::symlink_metadata(&path) {
            if err.kind() == std::io::ErrorKind::NotFound {
                return Err(super::fault::RepositoryStoreError::ObjectNotFound {
                    object_kind: "blob",
                    digest: digest.to_string(),
                });
            }
            return Err(super::fault::RepositoryStoreError::Io {
                context: format!("stat CAS blob {}", path.display()),
                message: err.to_string(),
            });
        }
        let bytes = super::fs::read_regular_file_bounded(&path, MAX_BLOB_BYTES as u64, "blob")?;
        let actual = molten_vcs_core::ContentDigest::of_bytes(&bytes);
        if actual != *digest {
            return Err(super::fault::RepositoryStoreError::IntegrityMismatch {
                object_kind: "blob",
                expected: digest.clone(),
                actual,
            });
        }
        debug_assert_eq!(actual, *digest);
        debug_assert!(bytes.len() <= MAX_BLOB_BYTES);
        Ok(bytes)
    }

    /// Returns a read-only [`super::fault::RepositoryStoreStatus`] summary.
    #[must_use]
    pub fn status(&self) -> super::fault::RepositoryStoreStatus {
        let active_workspaces_count = self.state.workspaces.values().filter(|ws| ws.active).count();
        super::fault::RepositoryStoreStatus {
            schema: "aspen.vcs.status.v1".to_string(),
            store_dir: self.root_dir.display().to_string(),
            last_applied_index: self.state.last_applied_index,
            last_applied_term: self.state.last_applied_term,
            state_digest: self.state.state_digest(),
            refs_count: self.state.refs.len(),
            commits_count: self.state.commit_parents.len(),
            jj_repos_count: self.state.jj_ops.len(),
            cobs_count: self.state.cobs.len(),
            active_workspaces_count,
            known_objects_count: self.state.known_object_digests().len(),
        }
    }
}

fn write_and_publish_temp_blob(
    tmp_path: &std::path::Path,
    final_path: &std::path::Path,
    bytes: &[u8],
    digest: &molten_vcs_core::ContentDigest,
    max_blob_bytes: u64,
) -> Result<(), super::fault::RepositoryStoreError> {
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(tmp_path).map_err(|err| {
        super::fault::RepositoryStoreError::Io {
            context: format!("create temp blob {}", tmp_path.display()),
            message: err.to_string(),
        }
    })?;
    file.write_all(bytes).map_err(|err| super::fault::RepositoryStoreError::Io {
        context: format!("write temp blob {}", tmp_path.display()),
        message: err.to_string(),
    })?;
    file.sync_all().map_err(|err| super::fault::RepositoryStoreError::Io {
        context: format!("sync temp blob {}", tmp_path.display()),
        message: err.to_string(),
    })?;
    drop(file);

    // Re-read & verify temp file BLAKE3 with bounded read before publishing.
    let written = super::fs::read_regular_file_bounded(tmp_path, max_blob_bytes, "blob")?;
    let actual = molten_vcs_core::ContentDigest::of_bytes(&written);
    if &actual != digest {
        return Err(super::fault::RepositoryStoreError::IntegrityMismatch {
            object_kind: "blob",
            expected: digest.clone(),
            actual,
        });
    }

    debug_assert_eq!(&actual, digest);
    debug_assert_eq!(written.len(), bytes.len());
    std::fs::rename(tmp_path, final_path).map_err(|err| super::fault::RepositoryStoreError::Io {
        context: format!("publish CAS blob {}", final_path.display()),
        message: err.to_string(),
    })
}
