//! Persistent BLAKE3 Content-Addressed Store (`blobs/<2-hex>/<64-hex>`) + Redb durable index
//! (`vcs.redb`) backing [`VcsStateMachine`].
//!
//! Security invariants:
//! - Every blob write verifies BLAKE3 integrity and publishes atomically via temp file + `sync_all`
//!   + `rename`.
//! - Every blob read checks `symlink_metadata` (refusing symlinks) and recomputes BLAKE3, failing
//!   closed on any on-disk corruption.
//! - Every tree/commit read re-verifies its canonical Merkle digest.
//! - Every state mutation commits the canonical Preserves snapshot and secondary indices inside a
//!   single Redb write transaction.

use std::fmt;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io::Read;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

use molten_vcs_core::CobRecord;
use molten_vcs_core::JjOperation;
use molten_vcs_core::RefRecord;
use molten_vcs_core::VcsApplyReceipt;
use molten_vcs_core::VcsCommand;
use molten_vcs_core::VcsCommit;
use molten_vcs_core::VcsDigest;
use molten_vcs_core::VcsModelError;
use molten_vcs_core::VcsStateError;
use molten_vcs_core::VcsStateMachine;
use molten_vcs_core::VcsTree;
use molten_vcs_core::validate_git_oid;
use molten_vcs_core::validate_relative_path;
use molten_vcs_core::validate_repo_name;
use redb::Database;
use redb::ReadableDatabase;
use redb::TableDefinition;
use serde::Deserialize;
use serde::Serialize;

const STATE_SNAPSHOT_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("vcs_state_snapshot_v1");
const REF_INDEX_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("vcs_ref_index_v1");
const JJ_OP_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("vcs_jj_ops_v1");
const COB_INDEX_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("vcs_cob_index_v1");
const GIT_TO_ASPEN_TABLE: TableDefinition<&str, &str> = TableDefinition::new("vcs_git_to_aspen_v1");
const ASPEN_TO_GIT_TABLE: TableDefinition<&str, &str> = TableDefinition::new("vcs_aspen_to_git_v1");
const TREE_OBJECTS_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("vcs_tree_objects_v1");
const COMMIT_OBJECTS_TABLE: TableDefinition<&str, &[u8]> = TableDefinition::new("vcs_commit_objects_v1");

const STATE_SNAPSHOT_KEY: &str = "current";
/// Maximum single blob size accepted by the store (64 MiB).
pub const MAX_BLOB_BYTES: usize = 64 * 1024 * 1024;
/// Maximum directory recursion/nesting depth permitted during repository/workspace traversal.
pub const MAX_TRAVERSAL_DEPTH: usize = 64;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Typed fail-closed errors returned by [`AspenVcsStore`] and bridge operations.
#[derive(Debug)]
pub enum VcsStoreError {
    Model(VcsModelError),
    State(VcsStateError),
    Io {
        context: String,
        message: String,
    },
    Database {
        context: String,
        message: String,
    },
    IntegrityMismatch {
        object_kind: &'static str,
        expected: VcsDigest,
        actual: VcsDigest,
    },
    SymlinkRejected {
        path: String,
    },
    ObjectNotFound {
        object_kind: &'static str,
        digest: String,
    },
    RefNotFound {
        repo: String,
        ref_name: String,
    },
    SubprocessFailed {
        program: &'static str,
        args: Vec<String>,
        status: Option<i32>,
        stderr: String,
    },
    OutputLimitExceeded {
        program: &'static str,
        limit_bytes: usize,
    },
    InvalidData {
        context: String,
        message: String,
    },
}

impl From<VcsModelError> for VcsStoreError {
    fn from(err: VcsModelError) -> Self {
        Self::Model(err)
    }
}

impl From<VcsStateError> for VcsStoreError {
    fn from(err: VcsStateError) -> Self {
        Self::State(err)
    }
}

impl fmt::Display for VcsStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Model(err) => write!(f, "{err}"),
            Self::State(err) => write!(f, "{err}"),
            Self::Io { context, message } => write!(f, "I/O error ({context}): {message}"),
            Self::Database { context, message } => {
                write!(f, "redb error ({context}): {message}")
            }
            Self::IntegrityMismatch {
                object_kind,
                expected,
                actual,
            } => write!(f, "BLAKE3 integrity mismatch for {object_kind}: expected {expected}, actual {actual}"),
            Self::SymlinkRejected { path } => {
                write!(f, "refusing symlink or non-regular path: {path}")
            }
            Self::ObjectNotFound { object_kind, digest } => write!(f, "{object_kind} object not found: {digest}"),
            Self::RefNotFound { repo, ref_name } => {
                write!(f, "ref not found: {repo} {ref_name}")
            }
            Self::SubprocessFailed {
                program,
                args,
                status,
                stderr,
            } => write!(f, "subprocess `{program}` {:?} failed (status={status:?}): {stderr}", args),
            Self::OutputLimitExceeded { program, limit_bytes } => {
                write!(f, "subprocess `{program}` output exceeded {limit_bytes} bytes")
            }
            Self::InvalidData { context, message } => {
                write!(f, "invalid data ({context}): {message}")
            }
        }
    }
}

impl std::error::Error for VcsStoreError {}

/// Read-only status summary emitted by `aspen-vcs status`.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct VcsStoreStatus {
    pub schema: String,
    pub store_dir: String,
    pub last_applied_index: u64,
    pub last_applied_term: u64,
    pub state_digest: VcsDigest,
    pub refs_count: usize,
    pub commits_count: usize,
    pub jj_repos_count: usize,
    pub cobs_count: usize,
    pub active_workspaces_count: usize,
    pub known_objects_count: usize,
}

/// Persistent BLAKE3 CAS + Redb-backed VCS store.
pub struct AspenVcsStore {
    root_dir: PathBuf,
    blobs_dir: PathBuf,
    tmp_dir: PathBuf,
    db: Database,
    state: VcsStateMachine,
}

impl AspenVcsStore {
    /// Opens or initializes an [`AspenVcsStore`] at `root_dir`.
    pub fn open(root_dir: impl AsRef<Path>) -> Result<Self, VcsStoreError> {
        let root_dir = root_dir.as_ref().to_path_buf();
        ensure_dir_no_symlink(&root_dir)?;
        let blobs_dir = root_dir.join("blobs");
        ensure_dir_no_symlink(&blobs_dir)?;
        let tmp_dir = blobs_dir.join(".tmp");
        ensure_dir_no_symlink(&tmp_dir)?;

        let db_path = root_dir.join("vcs.redb");
        reject_if_symlink(&db_path)?;
        let db = Database::create(&db_path).map_err(|err| VcsStoreError::Database {
            context: format!("open {}", db_path.display()),
            message: err.to_string(),
        })?;

        initialize_tables(&db)?;
        let state = load_state_snapshot(&db)?;

        Ok(Self {
            root_dir,
            blobs_dir,
            tmp_dir,
            db,
            state,
        })
    }

    /// Opens an existing [`AspenVcsStore`] strictly read-only without creating directories,
    /// creating `vcs.redb`, or starting any write transaction.
    pub fn open_read_only(root_dir: impl AsRef<Path>) -> Result<Self, VcsStoreError> {
        let root_dir = root_dir.as_ref().to_path_buf();
        let root_meta = fs::symlink_metadata(&root_dir).map_err(|err| VcsStoreError::Io {
            context: format!("stat store dir {}", root_dir.display()),
            message: err.to_string(),
        })?;
        if root_meta.file_type().is_symlink() || !root_meta.file_type().is_dir() {
            return Err(VcsStoreError::SymlinkRejected {
                path: root_dir.display().to_string(),
            });
        }

        let blobs_dir = root_dir.join("blobs");
        reject_if_symlink(&blobs_dir)?;
        let tmp_dir = blobs_dir.join(".tmp");
        reject_if_symlink(&tmp_dir)?;

        let db_path = root_dir.join("vcs.redb");
        let db_meta = fs::symlink_metadata(&db_path).map_err(|err| VcsStoreError::Io {
            context: format!("stat store database {}", db_path.display()),
            message: err.to_string(),
        })?;
        if db_meta.file_type().is_symlink() || !db_meta.file_type().is_file() {
            return Err(VcsStoreError::SymlinkRejected {
                path: db_path.display().to_string(),
            });
        }

        let db = Database::open(&db_path).map_err(|err| VcsStoreError::Database {
            context: format!("open read-only {}", db_path.display()),
            message: err.to_string(),
        })?;
        let state = load_state_snapshot(&db)?;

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
    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }

    /// Returns an immutable reference to the in-memory [`VcsStateMachine`].
    #[must_use]
    pub const fn state(&self) -> &VcsStateMachine {
        &self.state
    }

    /// Returns the path of a CAS blob file `blobs/<2-hex>/<64-hex>`.
    #[must_use]
    pub fn blob_path(&self, digest: &VcsDigest) -> PathBuf {
        self.blobs_dir.join(digest.shard_prefix()).join(digest.as_str())
    }

    /// Stores `bytes` into the BLAKE3 CAS with atomic temp-file + rename and integrity
    /// verification.
    pub fn put_blob(&self, bytes: &[u8]) -> Result<VcsDigest, VcsStoreError> {
        if bytes.len() > MAX_BLOB_BYTES {
            return Err(VcsStoreError::Model(VcsModelError::PayloadTooLarge {
                kind: "blob".to_string(),
                actual: bytes.len(),
                max: MAX_BLOB_BYTES,
            }));
        }
        let digest = VcsDigest::of_bytes(bytes);
        let shard_dir = self.blobs_dir.join(digest.shard_prefix());
        ensure_dir_no_symlink(&shard_dir)?;

        let final_path = shard_dir.join(digest.as_str());
        if fs::symlink_metadata(&final_path).is_ok() {
            // Verify existing on-disk blob integrity with bounded read before accepting dedup.
            let existing = read_regular_file_bounded(&final_path, MAX_BLOB_BYTES, "blob")?;
            let actual = VcsDigest::of_bytes(&existing);
            if actual != digest {
                return Err(VcsStoreError::IntegrityMismatch {
                    object_kind: "blob",
                    expected: digest,
                    actual,
                });
            }
            return Ok(digest);
        }

        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp_name = format!("{}-{}-{seq}.tmp", digest.as_str(), std::process::id());
        let tmp_path = self.tmp_dir.join(tmp_name);
        reject_if_symlink(&tmp_path)?;

        let write_result = (|| -> Result<(), VcsStoreError> {
            let mut file =
                OpenOptions::new().write(true).create_new(true).open(&tmp_path).map_err(|err| VcsStoreError::Io {
                    context: format!("create temp blob {}", tmp_path.display()),
                    message: err.to_string(),
                })?;
            file.write_all(bytes).map_err(|err| VcsStoreError::Io {
                context: format!("write temp blob {}", tmp_path.display()),
                message: err.to_string(),
            })?;
            file.sync_all().map_err(|err| VcsStoreError::Io {
                context: format!("sync temp blob {}", tmp_path.display()),
                message: err.to_string(),
            })?;
            drop(file);

            // Re-read & verify temp file BLAKE3 with bounded read before publishing.
            let written = read_regular_file_bounded(&tmp_path, MAX_BLOB_BYTES, "blob")?;
            let actual = VcsDigest::of_bytes(&written);
            if actual != digest {
                return Err(VcsStoreError::IntegrityMismatch {
                    object_kind: "blob",
                    expected: digest.clone(),
                    actual,
                });
            }

            fs::rename(&tmp_path, &final_path).map_err(|err| VcsStoreError::Io {
                context: format!("publish CAS blob {}", final_path.display()),
                message: err.to_string(),
            })?;
            Ok(())
        })();

        if write_result.is_err() {
            let _ = fs::remove_file(&tmp_path);
        }
        write_result?;
        Ok(digest)
    }

    /// Reads and BLAKE3-verifies a blob from the CAS. Fails closed on symlinks, oversized files,
    /// or corruption.
    pub fn get_blob(&self, digest: &VcsDigest) -> Result<Vec<u8>, VcsStoreError> {
        let shard_dir = self.blobs_dir.join(digest.shard_prefix());
        reject_if_symlink(&shard_dir)?;
        let path = shard_dir.join(digest.as_str());
        if let Err(err) = fs::symlink_metadata(&path) {
            if err.kind() == std::io::ErrorKind::NotFound {
                return Err(VcsStoreError::ObjectNotFound {
                    object_kind: "blob",
                    digest: digest.to_string(),
                });
            }
            return Err(VcsStoreError::Io {
                context: format!("stat CAS blob {}", path.display()),
                message: err.to_string(),
            });
        }
        let bytes = read_regular_file_bounded(&path, MAX_BLOB_BYTES, "blob")?;
        let actual = VcsDigest::of_bytes(&bytes);
        if actual != *digest {
            return Err(VcsStoreError::IntegrityMismatch {
                object_kind: "blob",
                expected: digest.clone(),
                actual,
            });
        }
        Ok(bytes)
    }

    /// Persists a verified [`VcsTree`] into Redb and the CAS.
    pub fn put_tree(&self, tree: &VcsTree) -> Result<VcsDigest, VcsStoreError> {
        tree.verify()?;
        let bytes = serde_json::to_vec(tree).map_err(|err| VcsStoreError::InvalidData {
            context: "encode VcsTree".to_string(),
            message: err.to_string(),
        })?;
        let _ = self.put_blob(&bytes)?;
        let tx = self.db.begin_write().map_err(|err| VcsStoreError::Database {
            context: "begin_write put_tree".to_string(),
            message: err.to_string(),
        })?;
        {
            let mut table = tx.open_table(TREE_OBJECTS_TABLE).map_err(|err| VcsStoreError::Database {
                context: "open TREE_OBJECTS_TABLE".to_string(),
                message: err.to_string(),
            })?;
            table.insert(tree.digest.as_str(), bytes.as_slice()).map_err(|err| VcsStoreError::Database {
                context: "insert VcsTree".to_string(),
                message: err.to_string(),
            })?;
        }
        tx.commit().map_err(|err| VcsStoreError::Database {
            context: "commit put_tree".to_string(),
            message: err.to_string(),
        })?;
        Ok(tree.digest.clone())
    }

    /// Loads and integrity-verifies a [`VcsTree`] by canonical `tree_digest`.
    pub fn get_tree(&self, tree_digest: &VcsDigest) -> Result<VcsTree, VcsStoreError> {
        let tx = self.db.begin_read().map_err(|err| VcsStoreError::Database {
            context: "begin_read get_tree".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(TREE_OBJECTS_TABLE).map_err(|err| VcsStoreError::Database {
            context: "open TREE_OBJECTS_TABLE".to_string(),
            message: err.to_string(),
        })?;
        let Some(guard) = table.get(tree_digest.as_str()).map_err(|err| VcsStoreError::Database {
            context: "get VcsTree".to_string(),
            message: err.to_string(),
        })?
        else {
            return Err(VcsStoreError::ObjectNotFound {
                object_kind: "tree",
                digest: tree_digest.to_string(),
            });
        };
        let tree: VcsTree = serde_json::from_slice(guard.value()).map_err(|err| VcsStoreError::InvalidData {
            context: "decode VcsTree".to_string(),
            message: err.to_string(),
        })?;
        tree.verify()?;
        if &tree.digest != tree_digest {
            return Err(VcsStoreError::IntegrityMismatch {
                object_kind: "tree",
                expected: tree_digest.clone(),
                actual: tree.digest,
            });
        }
        Ok(tree)
    }

    /// Persists a verified [`VcsCommit`] into Redb and the CAS.
    pub fn put_commit(&self, commit: &VcsCommit) -> Result<VcsDigest, VcsStoreError> {
        commit.verify()?;
        let bytes = serde_json::to_vec(commit).map_err(|err| VcsStoreError::InvalidData {
            context: "encode VcsCommit".to_string(),
            message: err.to_string(),
        })?;
        let _ = self.put_blob(&bytes)?;
        let tx = self.db.begin_write().map_err(|err| VcsStoreError::Database {
            context: "begin_write put_commit".to_string(),
            message: err.to_string(),
        })?;
        {
            let mut table = tx.open_table(COMMIT_OBJECTS_TABLE).map_err(|err| VcsStoreError::Database {
                context: "open COMMIT_OBJECTS_TABLE".to_string(),
                message: err.to_string(),
            })?;
            table
                .insert(commit.commit_digest.as_str(), bytes.as_slice())
                .map_err(|err| VcsStoreError::Database {
                    context: "insert VcsCommit".to_string(),
                    message: err.to_string(),
                })?;
        }
        tx.commit().map_err(|err| VcsStoreError::Database {
            context: "commit put_commit".to_string(),
            message: err.to_string(),
        })?;
        Ok(commit.commit_digest.clone())
    }

    /// Loads and integrity-verifies a [`VcsCommit`] by canonical `commit_digest`.
    pub fn get_commit(&self, commit_digest: &VcsDigest) -> Result<VcsCommit, VcsStoreError> {
        let tx = self.db.begin_read().map_err(|err| VcsStoreError::Database {
            context: "begin_read get_commit".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(COMMIT_OBJECTS_TABLE).map_err(|err| VcsStoreError::Database {
            context: "open COMMIT_OBJECTS_TABLE".to_string(),
            message: err.to_string(),
        })?;
        let Some(guard) = table.get(commit_digest.as_str()).map_err(|err| VcsStoreError::Database {
            context: "get VcsCommit".to_string(),
            message: err.to_string(),
        })?
        else {
            return Err(VcsStoreError::ObjectNotFound {
                object_kind: "commit",
                digest: commit_digest.to_string(),
            });
        };
        let commit: VcsCommit = serde_json::from_slice(guard.value()).map_err(|err| VcsStoreError::InvalidData {
            context: "decode VcsCommit".to_string(),
            message: err.to_string(),
        })?;
        commit.verify()?;
        if &commit.commit_digest != commit_digest {
            return Err(VcsStoreError::IntegrityMismatch {
                object_kind: "commit",
                expected: commit_digest.clone(),
                actual: commit.commit_digest,
            });
        }
        Ok(commit)
    }

    /// Records a bidirectional Git-OID <-> Aspen-`VcsDigest` mapping for `repo`.
    pub fn record_git_mapping(&self, repo: &str, git_oid: &str, aspen_digest: &VcsDigest) -> Result<(), VcsStoreError> {
        validate_repo_name(repo)?;
        validate_git_oid(git_oid)?;
        let git_key = format!("{repo}\0{git_oid}");
        let aspen_key = format!("{repo}\0{}", aspen_digest.as_str());
        let tx = self.db.begin_write().map_err(|err| VcsStoreError::Database {
            context: "begin_write record_git_mapping".to_string(),
            message: err.to_string(),
        })?;
        {
            let mut g2a = tx.open_table(GIT_TO_ASPEN_TABLE).map_err(|err| VcsStoreError::Database {
                context: "open GIT_TO_ASPEN_TABLE".to_string(),
                message: err.to_string(),
            })?;
            let mut a2g = tx.open_table(ASPEN_TO_GIT_TABLE).map_err(|err| VcsStoreError::Database {
                context: "open ASPEN_TO_GIT_TABLE".to_string(),
                message: err.to_string(),
            })?;
            g2a.insert(git_key.as_str(), aspen_digest.as_str()).map_err(|err| VcsStoreError::Database {
                context: "insert GIT_TO_ASPEN_TABLE".to_string(),
                message: err.to_string(),
            })?;
            a2g.insert(aspen_key.as_str(), git_oid).map_err(|err| VcsStoreError::Database {
                context: "insert ASPEN_TO_GIT_TABLE".to_string(),
                message: err.to_string(),
            })?;
        }
        tx.commit().map_err(|err| VcsStoreError::Database {
            context: "commit record_git_mapping".to_string(),
            message: err.to_string(),
        })?;
        Ok(())
    }

    /// Looks up the Aspen [`VcsDigest`] mapped to `(repo, git_oid)`.
    pub fn lookup_aspen_by_git(&self, repo: &str, git_oid: &str) -> Result<Option<VcsDigest>, VcsStoreError> {
        let key = format!("{repo}\0{git_oid}");
        let tx = self.db.begin_read().map_err(|err| VcsStoreError::Database {
            context: "begin_read lookup_aspen_by_git".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(GIT_TO_ASPEN_TABLE).map_err(|err| VcsStoreError::Database {
            context: "open GIT_TO_ASPEN_TABLE".to_string(),
            message: err.to_string(),
        })?;
        match table.get(key.as_str()).map_err(|err| VcsStoreError::Database {
            context: "get GIT_TO_ASPEN_TABLE".to_string(),
            message: err.to_string(),
        })? {
            Some(guard) => Ok(Some(VcsDigest::parse(guard.value())?)),
            None => Ok(None),
        }
    }

    /// Looks up the Git OID mapped to `(repo, aspen_digest)`.
    pub fn lookup_git_by_aspen(&self, repo: &str, aspen_digest: &VcsDigest) -> Result<Option<String>, VcsStoreError> {
        let key = format!("{repo}\0{}", aspen_digest.as_str());
        let tx = self.db.begin_read().map_err(|err| VcsStoreError::Database {
            context: "begin_read lookup_git_by_aspen".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(ASPEN_TO_GIT_TABLE).map_err(|err| VcsStoreError::Database {
            context: "open ASPEN_TO_GIT_TABLE".to_string(),
            message: err.to_string(),
        })?;
        Ok(table
            .get(key.as_str())
            .map_err(|err| VcsStoreError::Database {
                context: "get ASPEN_TO_GIT_TABLE".to_string(),
                message: err.to_string(),
            })?
            .map(|guard| guard.value().to_string()))
    }

    /// Applies one [`VcsCommand`] using the next monotonic local log index and persists atomically.
    pub fn apply_command(&mut self, cmd: VcsCommand) -> Result<VcsApplyReceipt, VcsStoreError> {
        let next_index =
            self.state.last_applied_index.checked_add(1).ok_or_else(|| VcsStateError::ArithmeticOverflow {
                field: "last_applied_index".to_string(),
            })?;
        let term = self.state.last_applied_term.max(1);
        self.apply_replicated(next_index, term, cmd)
    }

    /// Applies one Raft-replicated `(log_index, term, cmd)` and atomically persists snapshot +
    /// indices.
    pub fn apply_replicated(
        &mut self,
        log_index: u64,
        term: u64,
        cmd: VcsCommand,
    ) -> Result<VcsApplyReceipt, VcsStoreError> {
        let mut next_state = self.state.clone();
        let receipt = next_state.apply_committed(log_index, term, cmd)?;
        persist_state_and_indices(&self.db, &next_state)?;
        self.state = next_state;
        Ok(receipt)
    }

    /// Reads an indexed [`RefRecord`] directly from Redb.
    pub fn read_indexed_ref(&self, repo: &str, ref_name: &str) -> Result<Option<RefRecord>, VcsStoreError> {
        let key = format!("{repo}\0{ref_name}");
        let tx = self.db.begin_read().map_err(|err| VcsStoreError::Database {
            context: "begin_read read_indexed_ref".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(REF_INDEX_TABLE).map_err(|err| VcsStoreError::Database {
            context: "open REF_INDEX_TABLE".to_string(),
            message: err.to_string(),
        })?;
        match table.get(key.as_str()).map_err(|err| VcsStoreError::Database {
            context: "get REF_INDEX_TABLE".to_string(),
            message: err.to_string(),
        })? {
            Some(guard) => {
                let rec: RefRecord =
                    serde_json::from_slice(guard.value()).map_err(|err| VcsStoreError::InvalidData {
                        context: "decode RefRecord".to_string(),
                        message: err.to_string(),
                    })?;
                Ok(Some(rec))
            }
            None => Ok(None),
        }
    }

    /// Reads an indexed [`JjOperation`] directly from Redb.
    pub fn read_indexed_jj_op(&self, repo: &str, op_id: &VcsDigest) -> Result<Option<JjOperation>, VcsStoreError> {
        let key = format!("{repo}\0{}", op_id.as_str());
        let tx = self.db.begin_read().map_err(|err| VcsStoreError::Database {
            context: "begin_read read_indexed_jj_op".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(JJ_OP_TABLE).map_err(|err| VcsStoreError::Database {
            context: "open JJ_OP_TABLE".to_string(),
            message: err.to_string(),
        })?;
        match table.get(key.as_str()).map_err(|err| VcsStoreError::Database {
            context: "get JJ_OP_TABLE".to_string(),
            message: err.to_string(),
        })? {
            Some(guard) => {
                let op: JjOperation =
                    serde_json::from_slice(guard.value()).map_err(|err| VcsStoreError::InvalidData {
                        context: "decode JjOperation".to_string(),
                        message: err.to_string(),
                    })?;
                Ok(Some(op))
            }
            None => Ok(None),
        }
    }

    /// Reads an indexed [`CobRecord`] directly from Redb.
    pub fn read_indexed_cob(
        &self,
        repo: &str,
        cob_type: &str,
        object_id: &str,
    ) -> Result<Option<CobRecord>, VcsStoreError> {
        let key = format!("{repo}\0{cob_type}\0{object_id}");
        let tx = self.db.begin_read().map_err(|err| VcsStoreError::Database {
            context: "begin_read read_indexed_cob".to_string(),
            message: err.to_string(),
        })?;
        let table = tx.open_table(COB_INDEX_TABLE).map_err(|err| VcsStoreError::Database {
            context: "open COB_INDEX_TABLE".to_string(),
            message: err.to_string(),
        })?;
        match table.get(key.as_str()).map_err(|err| VcsStoreError::Database {
            context: "get COB_INDEX_TABLE".to_string(),
            message: err.to_string(),
        })? {
            Some(guard) => {
                let cob: CobRecord =
                    serde_json::from_slice(guard.value()).map_err(|err| VcsStoreError::InvalidData {
                        context: "decode CobRecord".to_string(),
                        message: err.to_string(),
                    })?;
                Ok(Some(cob))
            }
            None => Ok(None),
        }
    }

    /// Returns a read-only [`VcsStoreStatus`] summary.
    #[must_use]
    pub fn status(&self) -> VcsStoreStatus {
        let active_workspaces_count = self.state.workspaces.values().filter(|ws| ws.active).count();
        VcsStoreStatus {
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

fn initialize_tables(db: &Database) -> Result<(), VcsStoreError> {
    let tx = db.begin_write().map_err(|err| VcsStoreError::Database {
        context: "initialize_tables begin_write".to_string(),
        message: err.to_string(),
    })?;
    let _ = tx.open_table(STATE_SNAPSHOT_TABLE).map_err(|err| VcsStoreError::Database {
        context: "init STATE_SNAPSHOT_TABLE".to_string(),
        message: err.to_string(),
    })?;
    let _ = tx.open_table(REF_INDEX_TABLE).map_err(|err| VcsStoreError::Database {
        context: "init REF_INDEX_TABLE".to_string(),
        message: err.to_string(),
    })?;
    let _ = tx.open_table(JJ_OP_TABLE).map_err(|err| VcsStoreError::Database {
        context: "init JJ_OP_TABLE".to_string(),
        message: err.to_string(),
    })?;
    let _ = tx.open_table(COB_INDEX_TABLE).map_err(|err| VcsStoreError::Database {
        context: "init COB_INDEX_TABLE".to_string(),
        message: err.to_string(),
    })?;
    let _ = tx.open_table(GIT_TO_ASPEN_TABLE).map_err(|err| VcsStoreError::Database {
        context: "init GIT_TO_ASPEN_TABLE".to_string(),
        message: err.to_string(),
    })?;
    let _ = tx.open_table(ASPEN_TO_GIT_TABLE).map_err(|err| VcsStoreError::Database {
        context: "init ASPEN_TO_GIT_TABLE".to_string(),
        message: err.to_string(),
    })?;
    let _ = tx.open_table(TREE_OBJECTS_TABLE).map_err(|err| VcsStoreError::Database {
        context: "init TREE_OBJECTS_TABLE".to_string(),
        message: err.to_string(),
    })?;
    let _ = tx.open_table(COMMIT_OBJECTS_TABLE).map_err(|err| VcsStoreError::Database {
        context: "init COMMIT_OBJECTS_TABLE".to_string(),
        message: err.to_string(),
    })?;
    tx.commit().map_err(|err| VcsStoreError::Database {
        context: "initialize_tables commit".to_string(),
        message: err.to_string(),
    })?;
    Ok(())
}

fn load_state_snapshot(db: &Database) -> Result<VcsStateMachine, VcsStoreError> {
    let tx = db.begin_read().map_err(|err| VcsStoreError::Database {
        context: "load_state_snapshot begin_read".to_string(),
        message: err.to_string(),
    })?;
    let table = tx.open_table(STATE_SNAPSHOT_TABLE).map_err(|err| VcsStoreError::Database {
        context: "open STATE_SNAPSHOT_TABLE".to_string(),
        message: err.to_string(),
    })?;
    match table.get(STATE_SNAPSHOT_KEY).map_err(|err| VcsStoreError::Database {
        context: "get STATE_SNAPSHOT_KEY".to_string(),
        message: err.to_string(),
    })? {
        Some(guard) => Ok(VcsStateMachine::decode_snapshot_preserves(guard.value())?),
        None => Ok(VcsStateMachine::default()),
    }
}

fn persist_state_and_indices(db: &Database, state: &VcsStateMachine) -> Result<(), VcsStoreError> {
    let snapshot_bytes = state.encode_snapshot_preserves()?;
    let tx = db.begin_write().map_err(|err| VcsStoreError::Database {
        context: "persist_state begin_write".to_string(),
        message: err.to_string(),
    })?;
    {
        let mut snap_tbl = tx.open_table(STATE_SNAPSHOT_TABLE).map_err(|err| VcsStoreError::Database {
            context: "open STATE_SNAPSHOT_TABLE".to_string(),
            message: err.to_string(),
        })?;
        snap_tbl
            .insert(STATE_SNAPSHOT_KEY, snapshot_bytes.as_slice())
            .map_err(|err| VcsStoreError::Database {
                context: "insert STATE_SNAPSHOT_KEY".to_string(),
                message: err.to_string(),
            })?;

        let mut ref_tbl = tx.open_table(REF_INDEX_TABLE).map_err(|err| VcsStoreError::Database {
            context: "open REF_INDEX_TABLE".to_string(),
            message: err.to_string(),
        })?;
        for ((repo, ref_name), rec) in &state.refs {
            let key = format!("{repo}\0{ref_name}");
            let val = serde_json::to_vec(rec).map_err(|err| VcsStoreError::InvalidData {
                context: "encode RefRecord".to_string(),
                message: err.to_string(),
            })?;
            ref_tbl.insert(key.as_str(), val.as_slice()).map_err(|err| VcsStoreError::Database {
                context: "insert REF_INDEX_TABLE".to_string(),
                message: err.to_string(),
            })?;
        }

        let mut jj_tbl = tx.open_table(JJ_OP_TABLE).map_err(|err| VcsStoreError::Database {
            context: "open JJ_OP_TABLE".to_string(),
            message: err.to_string(),
        })?;
        for (repo, log_state) in &state.jj_ops {
            for (op_id, op) in &log_state.operations {
                let key = format!("{repo}\0{}", op_id.as_str());
                let val = serde_json::to_vec(op).map_err(|err| VcsStoreError::InvalidData {
                    context: "encode JjOperation".to_string(),
                    message: err.to_string(),
                })?;
                jj_tbl.insert(key.as_str(), val.as_slice()).map_err(|err| VcsStoreError::Database {
                    context: "insert JJ_OP_TABLE".to_string(),
                    message: err.to_string(),
                })?;
            }
        }

        let mut cob_tbl = tx.open_table(COB_INDEX_TABLE).map_err(|err| VcsStoreError::Database {
            context: "open COB_INDEX_TABLE".to_string(),
            message: err.to_string(),
        })?;
        for ((repo, cob_type, object_id), cob) in &state.cobs {
            let key = format!("{repo}\0{cob_type}\0{object_id}");
            let val = serde_json::to_vec(cob).map_err(|err| VcsStoreError::InvalidData {
                context: "encode CobRecord".to_string(),
                message: err.to_string(),
            })?;
            cob_tbl.insert(key.as_str(), val.as_slice()).map_err(|err| VcsStoreError::Database {
                context: "insert COB_INDEX_TABLE".to_string(),
                message: err.to_string(),
            })?;
        }
    }
    tx.commit().map_err(|err| VcsStoreError::Database {
        context: "persist_state commit".to_string(),
        message: err.to_string(),
    })?;
    Ok(())
}

/// Reads a regular, non-symlink file strictly bounded to at most `max_bytes`.
///
/// Fails closed with `SymlinkRejected` if `path` is a symlink or non-regular file, and with
/// `VcsModelError::PayloadTooLarge` if either `metadata.len()` or the bytes read via
/// `Read::take(max_bytes + 1)` exceed `max_bytes`.
pub fn read_regular_file_bounded(path: &Path, max_bytes: usize, kind: &str) -> Result<Vec<u8>, VcsStoreError> {
    let meta = fs::symlink_metadata(path).map_err(|err| VcsStoreError::Io {
        context: format!("symlink_metadata {}", path.display()),
        message: err.to_string(),
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_file() {
        return Err(VcsStoreError::SymlinkRejected {
            path: path.display().to_string(),
        });
    }
    if meta.len() > max_bytes as u64 {
        return Err(VcsStoreError::Model(VcsModelError::PayloadTooLarge {
            kind: kind.to_string(),
            actual: usize::try_from(meta.len()).unwrap_or(usize::MAX),
            max: max_bytes,
        }));
    }
    let file = File::open(path).map_err(|err| VcsStoreError::Io {
        context: format!("open {}", path.display()),
        message: err.to_string(),
    })?;
    let mut limited = file.take((max_bytes as u64).saturating_add(1));
    let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0).min(max_bytes));
    limited.read_to_end(&mut bytes).map_err(|err| VcsStoreError::Io {
        context: format!("read {}", path.display()),
        message: err.to_string(),
    })?;
    if bytes.len() > max_bytes {
        return Err(VcsStoreError::Model(VcsModelError::PayloadTooLarge {
            kind: kind.to_string(),
            actual: bytes.len(),
            max: max_bytes,
        }));
    }
    Ok(bytes)
}

/// Ensures `path` is not a symlink (if it exists).
pub fn reject_if_symlink(path: &Path) -> Result<(), VcsStoreError> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(VcsStoreError::SymlinkRejected {
            path: path.display().to_string(),
        }),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(VcsStoreError::Io {
            context: format!("symlink_metadata {}", path.display()),
            message: err.to_string(),
        }),
    }
}

/// Creates directory `dir` (and parents) while verifying `dir` itself is not a symlink.
pub fn ensure_dir_no_symlink(dir: &Path) -> Result<(), VcsStoreError> {
    if let Ok(meta) = fs::symlink_metadata(dir) {
        if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
            return Err(VcsStoreError::SymlinkRejected {
                path: dir.display().to_string(),
            });
        }
        return Ok(());
    }
    fs::create_dir_all(dir).map_err(|err| VcsStoreError::Io {
        context: format!("create_dir_all {}", dir.display()),
        message: err.to_string(),
    })?;
    let meta = fs::symlink_metadata(dir).map_err(|err| VcsStoreError::Io {
        context: format!("verify dir {}", dir.display()),
        message: err.to_string(),
    })?;
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        return Err(VcsStoreError::SymlinkRejected {
            path: dir.display().to_string(),
        });
    }
    Ok(())
}

/// Validates `rel_path` and checks every existing path component beneath `base_dir` is NOT a
/// symlink.
pub fn resolve_safe_child_path(base_dir: &Path, rel_path: &str) -> Result<PathBuf, VcsStoreError> {
    validate_relative_path(rel_path)?;
    reject_if_symlink(base_dir)?;
    let mut cursor = base_dir.to_path_buf();
    for segment in rel_path.split('/') {
        cursor.push(segment);
        reject_if_symlink(&cursor)?;
    }
    Ok(cursor)
}

/// Safely creates parent directories and writes `bytes` to `base_dir / rel_path`, rejecting
/// symlinks.
pub fn write_verified_file(base_dir: &Path, rel_path: &str, bytes: &[u8]) -> Result<PathBuf, VcsStoreError> {
    let dest = resolve_safe_child_path(base_dir, rel_path)?;
    if let Some(parent) = dest.parent() {
        let mut cursor = base_dir.to_path_buf();
        if let Ok(rel_parent) = parent.strip_prefix(base_dir) {
            for comp in rel_parent.components() {
                cursor.push(comp);
                ensure_dir_no_symlink(&cursor)?;
            }
        }
    }
    reject_if_symlink(&dest)?;
    fs::write(&dest, bytes).map_err(|err| VcsStoreError::Io {
        context: format!("write materialized file {}", dest.display()),
        message: err.to_string(),
    })?;
    Ok(dest)
}
