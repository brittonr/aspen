//! Error and status types for [`super::AspenRepositoryStore`].

/// Typed fail-closed errors returned by [`super::AspenRepositoryStore`] and bridge operations.
#[derive(Debug)]
#[octet::sealed_enum]
pub enum RepositoryStoreError {
    Model(molten_vcs_core::ModelError),
    State(molten_vcs_core::StateError),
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
        expected: molten_vcs_core::ContentDigest,
        actual: molten_vcs_core::ContentDigest,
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

impl From<molten_vcs_core::ModelError> for RepositoryStoreError {
    fn from(err: molten_vcs_core::ModelError) -> Self {
        Self::Model(err)
    }
}

impl From<molten_vcs_core::StateError> for RepositoryStoreError {
    fn from(err: molten_vcs_core::StateError) -> Self {
        Self::State(err)
    }
}

impl std::fmt::Display for RepositoryStoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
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

impl std::error::Error for RepositoryStoreError {}

/// Read-only status summary emitted by `aspen-vcs status`.
#[derive(Clone, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RepositoryStoreStatus {
    pub schema: String,
    pub store_dir: String,
    pub last_applied_index: u64,
    pub last_applied_term: u64,
    pub state_digest: molten_vcs_core::ContentDigest,
    pub refs_count: usize,
    pub commits_count: usize,
    pub jj_repos_count: usize,
    pub cobs_count: usize,
    pub active_workspaces_count: usize,
    pub known_objects_count: usize,
}
