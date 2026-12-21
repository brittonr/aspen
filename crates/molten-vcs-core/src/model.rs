//! Content-addressed VCS data model (`VcsDigest`, `VcsBlob`, `VcsTreeEntry`, `VcsTree`,
//! `VcsCommit`) with canonical BLAKE3 identity and strict path/identifier validation.

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::fmt;

use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use serde::Serializer;

/// Domain tag for canonical VCS Merkle tree digests.
pub const VCS_TREE_DOMAIN: &[u8] = b"aspen.vcs.tree.v1\0";
/// Domain tag for canonical VCS commit digests.
pub const VCS_COMMIT_DOMAIN: &[u8] = b"aspen.vcs.commit.v1\0";
/// Domain tag for canonical VCS state machine root digests.
pub const VCS_STATE_DOMAIN: &[u8] = b"aspen.vcs.state.v1\0";
/// Preserves record label for canonical state machine snapshots.
pub const VCS_SNAPSHOT_PRESERVES_LABEL: &str = "aspen.vcs.snapshot.v1";

/// Maximum length in bytes of a validated VCS relative path.
pub const MAX_PATH_BYTES: usize = 4_096;
/// Maximum length in bytes of a validated identifier (repo, ref, agent, actor, cob type/id).
pub const MAX_IDENTIFIER_BYTES: usize = 256;
/// Maximum length in bytes of a commit author field.
pub const MAX_AUTHOR_BYTES: usize = 512;
/// Maximum length in bytes of a commit message.
pub const MAX_MESSAGE_BYTES: usize = 65_536;
/// Maximum number of entries allowed in a single tree object.
pub const MAX_TREE_ENTRIES: usize = 1_000_000;

/// Errors produced while validating or constructing canonical VCS model objects.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub enum VcsModelError {
    InvalidDigest { value: String },
    InvalidPath { path: String, reason: String },
    DuplicateTreePath { path: String },
    InvalidIdentifier { kind: String, value: String },
    InvalidGitOid { value: String },
    BlobDigestMismatch { expected: VcsDigest, actual: VcsDigest },
    CommitDigestMismatch { expected: VcsDigest, actual: VcsDigest },
    TreeDigestMismatch { expected: VcsDigest, actual: VcsDigest },
    PayloadTooLarge { kind: String, actual: usize, max: usize },
    Serialization { message: String },
}

impl fmt::Display for VcsModelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidDigest { value } => {
                write!(f, "invalid lowercase 64-hex BLAKE3 digest: {value}")
            }
            Self::InvalidPath { path, reason } => {
                write!(f, "invalid relative VCS path `{path}`: {reason}")
            }
            Self::DuplicateTreePath { path } => {
                write!(f, "duplicate tree entry path: {path}")
            }
            Self::InvalidIdentifier { kind, value } => {
                write!(f, "invalid {kind} identifier: {value}")
            }
            Self::InvalidGitOid { value } => {
                write!(f, "invalid git object id (expected 40 or 64 lowercase hex): {value}")
            }
            Self::BlobDigestMismatch { expected, actual } => {
                write!(f, "blob digest mismatch: expected {expected}, got {actual}")
            }
            Self::CommitDigestMismatch { expected, actual } => {
                write!(f, "commit digest mismatch: expected {expected}, got {actual}")
            }
            Self::TreeDigestMismatch { expected, actual } => {
                write!(f, "tree digest mismatch: expected {expected}, got {actual}")
            }
            Self::PayloadTooLarge { kind, actual, max } => {
                write!(f, "{kind} exceeds maximum size: {actual} > {max}")
            }
            Self::Serialization { message } => write!(f, "serialization error: {message}"),
        }
    }
}

impl core::error::Error for VcsModelError {}

/// Validated lowercase 64-hex BLAKE3 digest newtype.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(Hash)]
#[derive(Ord)]
#[derive(PartialEq)]
#[derive(PartialOrd)]
pub struct VcsDigest(String);

impl VcsDigest {
    /// Parses and validates a lowercase 64-character hexadecimal BLAKE3 digest.
    pub fn parse(raw: &str) -> Result<Self, VcsModelError> {
        if raw.len() != 64 || !raw.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(VcsModelError::InvalidDigest { value: raw.to_string() });
        }
        Ok(Self(raw.to_string()))
    }

    /// Computes the raw BLAKE3 digest of `bytes`.
    #[must_use]
    pub fn of_bytes(bytes: &[u8]) -> Self {
        let hash = blake3::hash(bytes);
        Self(hash.to_hex().as_str().to_string())
    }

    /// Computes a length-prefixed, domain-separated BLAKE3 digest over `parts`.
    #[must_use]
    pub fn of_domain_parts(domain: &[u8], parts: &[&[u8]]) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(domain);
        hasher.update(&(parts.len() as u64).to_le_bytes());
        for part in parts {
            hasher.update(&(part.len() as u64).to_le_bytes());
            hasher.update(part);
        }
        Self(hasher.finalize().to_hex().as_str().to_string())
    }

    /// Returns the validated lowercase 64-hex string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the two-character CAS shard prefix (first two hex characters).
    #[must_use]
    pub fn shard_prefix(&self) -> &str {
        self.0.get(..2).unwrap_or("00")
    }
}

impl fmt::Display for VcsDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Serialize for VcsDigest {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for VcsDigest {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

/// Strictly validates a relative VCS tree path.
///
/// Rejects empty paths, leading/trailing `/`, `//`, `\`, NUL/control bytes, `.` or `..` segments,
/// and paths exceeding [`MAX_PATH_BYTES`].
pub fn validate_relative_path(path: &str) -> Result<(), VcsModelError> {
    if path.is_empty() {
        return Err(VcsModelError::InvalidPath {
            path: path.to_string(),
            reason: "path must not be empty".to_string(),
        });
    }
    if path.len() > MAX_PATH_BYTES {
        return Err(VcsModelError::InvalidPath {
            path: path.to_string(),
            reason: format!("path exceeds {MAX_PATH_BYTES} bytes"),
        });
    }
    if path.starts_with('/') {
        return Err(VcsModelError::InvalidPath {
            path: path.to_string(),
            reason: "leading slash is forbidden".to_string(),
        });
    }
    if path.ends_with('/') {
        return Err(VcsModelError::InvalidPath {
            path: path.to_string(),
            reason: "trailing slash is forbidden".to_string(),
        });
    }
    if path.contains("//") {
        return Err(VcsModelError::InvalidPath {
            path: path.to_string(),
            reason: "empty path segment `//` is forbidden".to_string(),
        });
    }
    if path.bytes().any(|b| b == 0 || b == b'\\' || b < 0x20 || b == 0x7f) {
        return Err(VcsModelError::InvalidPath {
            path: path.to_string(),
            reason: "NUL, backslash, and control characters are forbidden".to_string(),
        });
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(VcsModelError::InvalidPath {
                path: path.to_string(),
                reason: "`.` and `..` path segments are forbidden".to_string(),
            });
        }
    }
    Ok(())
}

/// Validates a repository name (e.g. `OnixResearch/aspen` or `aspen`).
pub fn validate_repo_name(repo: &str) -> Result<(), VcsModelError> {
    validate_hierarchical_identifier("repo", repo)
}

/// Validates a VCS reference name (must begin with `refs/`).
pub fn validate_ref_name(ref_name: &str) -> Result<(), VcsModelError> {
    if !ref_name.starts_with("refs/") || ref_name.contains("@{") {
        return Err(VcsModelError::InvalidIdentifier {
            kind: "ref_name".to_string(),
            value: ref_name.to_string(),
        });
    }
    validate_hierarchical_identifier("ref_name", ref_name)
}

/// Validates a generic single or scoped identifier (workspace id, agent id, actor id, cob type/id).
pub fn validate_identifier(kind: &str, value: &str) -> Result<(), VcsModelError> {
    if value.is_empty()
        || value.len() > MAX_IDENTIFIER_BYTES
        || value.contains("..")
        || !value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':' | b'/'))
    {
        return Err(VcsModelError::InvalidIdentifier {
            kind: kind.to_string(),
            value: value.to_string(),
        });
    }
    if value.starts_with('/') || value.ends_with('/') || value.contains("//") {
        return Err(VcsModelError::InvalidIdentifier {
            kind: kind.to_string(),
            value: value.to_string(),
        });
    }
    Ok(())
}

fn validate_hierarchical_identifier(kind: &str, value: &str) -> Result<(), VcsModelError> {
    if value.is_empty()
        || value.len() > MAX_IDENTIFIER_BYTES
        || value.starts_with('/')
        || value.ends_with('/')
        || value.contains("//")
    {
        return Err(VcsModelError::InvalidIdentifier {
            kind: kind.to_string(),
            value: value.to_string(),
        });
    }
    for segment in value.split('/') {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.starts_with('.')
            || !segment.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+'))
        {
            return Err(VcsModelError::InvalidIdentifier {
                kind: kind.to_string(),
                value: value.to_string(),
            });
        }
    }
    Ok(())
}

/// Validates a lowercase hexadecimal Git object ID (40-hex SHA-1 or 64-hex SHA-256).
pub fn validate_git_oid(oid: &str) -> Result<(), VcsModelError> {
    if (oid.len() != 40 && oid.len() != 64) || !oid.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(VcsModelError::InvalidGitOid { value: oid.to_string() });
    }
    Ok(())
}

/// Canonical file mode for a [`VcsTreeEntry`].
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(Hash)]
#[derive(Ord)]
#[derive(PartialEq)]
#[derive(PartialOrd)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub enum VcsFileMode {
    Regular,
    Executable,
    Symlink,
}

impl VcsFileMode {
    /// Returns the Git octal mode string.
    #[must_use]
    pub const fn as_git_mode(self) -> &'static str {
        match self {
            Self::Regular => "100644",
            Self::Executable => "100755",
            Self::Symlink => "120000",
        }
    }

    /// Parses a Git octal mode string into a [`VcsFileMode`].
    #[must_use]
    pub fn from_git_mode(mode: &str) -> Option<Self> {
        match mode {
            "100644" => Some(Self::Regular),
            "100755" => Some(Self::Executable),
            "120000" => Some(Self::Symlink),
            _ => None,
        }
    }
}

/// Content-addressed raw file blob.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct VcsBlob {
    pub digest: VcsDigest,
    pub size_bytes: u64,
    pub bytes: Vec<u8>,
}

impl VcsBlob {
    /// Constructs a [`VcsBlob`] and computes its canonical BLAKE3 digest.
    #[must_use]
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        let digest = VcsDigest::of_bytes(&bytes);
        let size_bytes = bytes.len() as u64;
        Self {
            digest,
            size_bytes,
            bytes,
        }
    }

    /// Verifies that the stored bytes match `self.digest` and `self.size_bytes`.
    pub fn verify(&self) -> Result<(), VcsModelError> {
        let actual = VcsDigest::of_bytes(&self.bytes);
        if actual != self.digest {
            return Err(VcsModelError::BlobDigestMismatch {
                expected: self.digest.clone(),
                actual,
            });
        }
        if self.size_bytes != self.bytes.len() as u64 {
            return Err(VcsModelError::Serialization {
                message: format!("blob size mismatch: metadata {} != actual {}", self.size_bytes, self.bytes.len()),
            });
        }
        Ok(())
    }
}

/// One validated file entry inside a canonical [`VcsTree`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct VcsTreeEntry {
    pub path: String,
    pub blob_digest: VcsDigest,
    pub mode: VcsFileMode,
    pub size_bytes: u64,
}

impl VcsTreeEntry {
    /// Constructs a [`VcsTreeEntry`] after validating its relative path.
    pub fn new(
        path: String,
        blob_digest: VcsDigest,
        mode: VcsFileMode,
        size_bytes: u64,
    ) -> Result<Self, VcsModelError> {
        validate_relative_path(&path)?;
        Ok(Self {
            path,
            blob_digest,
            mode,
            size_bytes,
        })
    }
}

/// Computes the canonical sorted Merkle tree digest over `entries`.
///
/// Validates every path, sorts entries strictly by path, and rejects duplicate paths.
pub fn compute_tree_digest(entries: &[VcsTreeEntry]) -> Result<VcsDigest, VcsModelError> {
    if entries.len() > MAX_TREE_ENTRIES {
        return Err(VcsModelError::PayloadTooLarge {
            kind: "tree_entries".to_string(),
            actual: entries.len(),
            max: MAX_TREE_ENTRIES,
        });
    }
    let mut sorted: Vec<&VcsTreeEntry> = Vec::with_capacity(entries.len());
    for entry in entries {
        validate_relative_path(&entry.path)?;
        sorted.push(entry);
    }
    sorted.sort_by(|a, b| a.path.cmp(&b.path));

    let mut seen = BTreeSet::new();
    let mut hasher = blake3::Hasher::new();
    hasher.update(VCS_TREE_DOMAIN);
    hasher.update(&(sorted.len() as u64).to_le_bytes());

    for entry in sorted {
        if !seen.insert(entry.path.as_str()) {
            return Err(VcsModelError::DuplicateTreePath {
                path: entry.path.clone(),
            });
        }
        hasher.update(&(entry.path.len() as u64).to_le_bytes());
        hasher.update(entry.path.as_bytes());
        let mode_str = entry.mode.as_git_mode();
        hasher.update(&(mode_str.len() as u64).to_le_bytes());
        hasher.update(mode_str.as_bytes());
        hasher.update(entry.blob_digest.as_str().as_bytes());
        hasher.update(&entry.size_bytes.to_le_bytes());
    }

    Ok(VcsDigest(hasher.finalize().to_hex().as_str().to_string()))
}

/// Canonical, sorted, duplicate-free Merkle tree of [`VcsTreeEntry`] records.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct VcsTree {
    pub entries: Vec<VcsTreeEntry>,
    pub digest: VcsDigest,
}

impl VcsTree {
    /// Builds a canonical [`VcsTree`] by validating, sorting, deduplicating, and digesting
    /// `entries`.
    pub fn from_entries(mut entries: Vec<VcsTreeEntry>) -> Result<Self, VcsModelError> {
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        let digest = compute_tree_digest(&entries)?;
        Ok(Self { entries, digest })
    }

    /// Re-verifies every entry path, sort order, uniqueness, and canonical tree digest.
    pub fn verify(&self) -> Result<(), VcsModelError> {
        for window in self.entries.windows(2) {
            if let [left, right] = window
                && left.path >= right.path
            {
                if left.path == right.path {
                    return Err(VcsModelError::DuplicateTreePath {
                        path: right.path.clone(),
                    });
                }
                return Err(VcsModelError::InvalidPath {
                    path: right.path.clone(),
                    reason: "tree entries are not canonically sorted".to_string(),
                });
            }
        }
        let actual = compute_tree_digest(&self.entries)?;
        if actual != self.digest {
            return Err(VcsModelError::TreeDigestMismatch {
                expected: self.digest.clone(),
                actual,
            });
        }
        Ok(())
    }
}

/// Content-addressed VCS commit with optional Git OID bridge tag.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct VcsCommit {
    pub parents: Vec<VcsDigest>,
    pub tree_digest: VcsDigest,
    pub author: String,
    pub timestamp_epoch: u64,
    pub message: String,
    pub git_oid: Option<String>,
    pub commit_digest: VcsDigest,
}

impl VcsCommit {
    /// Constructs a validated [`VcsCommit`] and computes its canonical `commit_digest`.
    pub fn new(
        parents: Vec<VcsDigest>,
        tree_digest: VcsDigest,
        author: String,
        timestamp_epoch: u64,
        message: String,
        git_oid: Option<String>,
    ) -> Result<Self, VcsModelError> {
        validate_commit_fields(&author, &message, git_oid.as_deref())?;
        let commit_digest =
            compute_commit_digest(&parents, &tree_digest, &author, timestamp_epoch, &message, git_oid.as_deref());
        Ok(Self {
            parents,
            tree_digest,
            author,
            timestamp_epoch,
            message,
            git_oid,
            commit_digest,
        })
    }

    /// Verifies commit metadata bounds, optional Git OID format, and `commit_digest`.
    pub fn verify(&self) -> Result<(), VcsModelError> {
        validate_commit_fields(&self.author, &self.message, self.git_oid.as_deref())?;
        let actual = compute_commit_digest(
            &self.parents,
            &self.tree_digest,
            &self.author,
            self.timestamp_epoch,
            &self.message,
            self.git_oid.as_deref(),
        );
        if actual != self.commit_digest {
            return Err(VcsModelError::CommitDigestMismatch {
                expected: self.commit_digest.clone(),
                actual,
            });
        }
        Ok(())
    }
}

fn validate_commit_fields(author: &str, message: &str, git_oid: Option<&str>) -> Result<(), VcsModelError> {
    if author.is_empty() || author.bytes().any(|b| b == 0) {
        return Err(VcsModelError::InvalidIdentifier {
            kind: "author".to_string(),
            value: author.to_string(),
        });
    }
    if author.len() > MAX_AUTHOR_BYTES {
        return Err(VcsModelError::PayloadTooLarge {
            kind: "author".to_string(),
            actual: author.len(),
            max: MAX_AUTHOR_BYTES,
        });
    }
    if message.len() > MAX_MESSAGE_BYTES {
        return Err(VcsModelError::PayloadTooLarge {
            kind: "message".to_string(),
            actual: message.len(),
            max: MAX_MESSAGE_BYTES,
        });
    }
    if let Some(oid) = git_oid {
        validate_git_oid(oid)?;
    }
    Ok(())
}

/// Computes the canonical BLAKE3 digest of a commit's fields.
#[must_use]
pub fn compute_commit_digest(
    parents: &[VcsDigest],
    tree_digest: &VcsDigest,
    author: &str,
    timestamp_epoch: u64,
    message: &str,
    git_oid: Option<&str>,
) -> VcsDigest {
    let mut hasher = blake3::Hasher::new();
    hasher.update(VCS_COMMIT_DOMAIN);
    hasher.update(&(parents.len() as u64).to_le_bytes());
    for parent in parents {
        hasher.update(parent.as_str().as_bytes());
    }
    hasher.update(tree_digest.as_str().as_bytes());
    hasher.update(&(author.len() as u64).to_le_bytes());
    hasher.update(author.as_bytes());
    hasher.update(&timestamp_epoch.to_le_bytes());
    hasher.update(&(message.len() as u64).to_le_bytes());
    hasher.update(message.as_bytes());
    match git_oid {
        Some(oid) => {
            hasher.update(&[1u8]);
            hasher.update(&(oid.len() as u64).to_le_bytes());
            hasher.update(oid.as_bytes());
        }
        None => {
            hasher.update(&[0u8]);
        }
    }
    VcsDigest(hasher.finalize().to_hex().as_str().to_string())
}
