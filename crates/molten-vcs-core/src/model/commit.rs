//! Content-addressed VCS commit object and canonical commit digest computation.

use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

use serde::Deserialize;
use serde::Serialize;

use super::MAX_AUTHOR_BYTES;
use super::MAX_MESSAGE_BYTES;
use super::VCS_COMMIT_DOMAIN;
use super::VcsDigest;
use super::VcsModelError;
use super::validate_git_oid;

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
    VcsDigest::from_validated_hex(hasher.finalize().to_hex().as_str().to_string())
}
