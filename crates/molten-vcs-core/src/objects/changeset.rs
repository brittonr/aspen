//! Content-addressed VCS commit object and canonical commit digest computation.

use alloc::string::ToString;

/// Content-addressed VCS commit with optional Git OID bridge tag.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct VcsCommit {
    pub parents: alloc::vec::Vec<super::VcsDigest>,
    pub tree_digest: super::VcsDigest,
    pub author: alloc::string::String,
    pub timestamp_epoch: u64,
    pub message: alloc::string::String,
    pub git_oid: Option<alloc::string::String>,
    pub commit_digest: super::VcsDigest,
}

/// Owned fields required to construct and digest a validated [`VcsCommit`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct VcsRevisionDraft {
    pub parents: alloc::vec::Vec<super::VcsDigest>,
    pub tree_digest: super::VcsDigest,
    pub author: alloc::string::String,
    pub timestamp_epoch: u64,
    pub message: alloc::string::String,
    pub git_oid: Option<alloc::string::String>,
}

/// Borrowed fields required to compute a canonical [`VcsCommit`] digest.
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
pub struct VcsRevisionDigestInput<'a> {
    pub parents: &'a [super::VcsDigest],
    pub tree_digest: &'a super::VcsDigest,
    pub author: &'a str,
    pub timestamp_epoch: u64,
    pub message: &'a str,
    pub git_oid: Option<&'a str>,
}

impl VcsCommit {
    /// Constructs a validated [`VcsCommit`] and computes its canonical `commit_digest`.
    pub fn new(draft: VcsRevisionDraft) -> Result<Self, super::VcsModelError> {
        let VcsRevisionDraft {
            parents,
            tree_digest,
            author,
            timestamp_epoch,
            message,
            git_oid,
        } = draft;
        validate_commit_fields(&author, &message, git_oid.as_deref())?;
        let commit_digest = compute_commit_digest(&VcsRevisionDigestInput {
            parents: &parents,
            tree_digest: &tree_digest,
            author: &author,
            timestamp_epoch,
            message: &message,
            git_oid: git_oid.as_deref(),
        });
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
    pub fn verify(&self) -> Result<(), super::VcsModelError> {
        validate_commit_fields(&self.author, &self.message, self.git_oid.as_deref())?;
        let actual = compute_commit_digest(&VcsRevisionDigestInput {
            parents: &self.parents,
            tree_digest: &self.tree_digest,
            author: &self.author,
            timestamp_epoch: self.timestamp_epoch,
            message: &self.message,
            git_oid: self.git_oid.as_deref(),
        });
        if actual != self.commit_digest {
            return Err(super::VcsModelError::CommitDigestMismatch {
                expected: self.commit_digest.clone(),
                actual,
            });
        }
        Ok(())
    }
}

fn validate_commit_fields(author: &str, message: &str, git_oid: Option<&str>) -> Result<(), super::VcsModelError> {
    if author.is_empty() || author.bytes().any(|b| b == 0) {
        return Err(super::VcsModelError::InvalidIdentifier {
            kind: "author".to_string(),
            value: author.to_string(),
        });
    }
    if author.len() > super::MAX_AUTHOR_BYTES {
        return Err(super::VcsModelError::PayloadTooLarge {
            kind: "author".to_string(),
            actual: author.len(),
            max: super::MAX_AUTHOR_BYTES,
        });
    }
    if message.len() > super::MAX_MESSAGE_BYTES {
        return Err(super::VcsModelError::PayloadTooLarge {
            kind: "message".to_string(),
            actual: message.len(),
            max: super::MAX_MESSAGE_BYTES,
        });
    }
    if let Some(oid) = git_oid {
        super::validate_git_oid(oid)?;
    }
    Ok(())
}

/// Computes the canonical BLAKE3 digest of a commit's fields.
#[must_use]
pub fn compute_commit_digest(input: &VcsRevisionDigestInput<'_>) -> super::VcsDigest {
    let mut hasher = blake3::Hasher::new();
    hasher.update(super::VCS_COMMIT_DOMAIN);
    hasher.update(&(input.parents.len() as u64).to_le_bytes());
    for parent in input.parents {
        hasher.update(parent.as_str().as_bytes());
    }
    hasher.update(input.tree_digest.as_str().as_bytes());
    hasher.update(&(input.author.len() as u64).to_le_bytes());
    hasher.update(input.author.as_bytes());
    hasher.update(&input.timestamp_epoch.to_le_bytes());
    hasher.update(&(input.message.len() as u64).to_le_bytes());
    hasher.update(input.message.as_bytes());
    match input.git_oid {
        Some(oid) => {
            hasher.update(&[1u8]);
            hasher.update(&(oid.len() as u64).to_le_bytes());
            hasher.update(oid.as_bytes());
        }
        None => {
            hasher.update(&[0u8]);
        }
    }
    super::VcsDigest::from_validated_hex(hasher.finalize().to_hex().as_str().to_string())
}
