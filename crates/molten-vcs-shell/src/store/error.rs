//! Error and status types for [`super::AspenVcsStore`].

use std::fmt;

use molten_vcs_core::VcsDigest;
use molten_vcs_core::VcsModelError;
use molten_vcs_core::VcsStateError;
use serde::Deserialize;
use serde::Serialize;

/// Typed fail-closed errors returned by [`super::AspenVcsStore`] and bridge operations.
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
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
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
