//! Content-addressed VCS commit object and canonical commit digest computation.

use alloc::string::ToString;

/// Content-addressed VCS commit with optional Git OID bridge tag.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct CommitRecord {
    pub parents: alloc::vec::Vec<super::ContentDigest>,
    pub tree_digest: super::ContentDigest,
    pub author: alloc::string::String,
    pub timestamp_epoch: u64,
    pub message: alloc::string::String,
    pub git_oid: Option<alloc::string::String>,
    pub commit_digest: super::ContentDigest,
}

/// Owned fields required to construct and digest a validated [`CommitRecord`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
pub struct RevisionDraft {
    pub parents: alloc::vec::Vec<super::ContentDigest>,
    pub tree_digest: super::ContentDigest,
    pub author: alloc::string::String,
    pub timestamp_epoch: u64,
    pub message: alloc::string::String,
    pub git_oid: Option<alloc::string::String>,
}

/// Borrowed fields required to compute a canonical [`CommitRecord`] digest.
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
pub struct RevisionDigestInput<'a> {
    pub parents: &'a [super::ContentDigest],
    pub tree_digest: &'a super::ContentDigest,
    pub author: &'a str,
    pub timestamp_epoch: u64,
    pub message: &'a str,
    pub git_oid: Option<&'a str>,
}

impl CommitRecord {
    /// Constructs a validated [`CommitRecord`] and computes its canonical `commit_digest`.
    pub fn new(draft: RevisionDraft) -> Result<Self, super::ModelError> {
        let RevisionDraft {
            parents,
            tree_digest,
            author,
            timestamp_epoch,
            message,
            git_oid,
        } = draft;
        validate_commit_fields(CommitFields {
            author: &author,
            message: &message,
            git_oid: git_oid.as_deref(),
        })?;
        let commit_digest = compute_commit_digest(&RevisionDigestInput {
            parents: &parents,
            tree_digest: &tree_digest,
            author: &author,
            timestamp_epoch,
            message: &message,
            git_oid: git_oid.as_deref(),
        });
        debug_assert!(!author.is_empty());
        debug_assert!(!commit_digest.as_str().is_empty());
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
    pub fn verify(&self) -> Result<(), super::ModelError> {
        validate_commit_fields(CommitFields {
            author: &self.author,
            message: &self.message,
            git_oid: self.git_oid.as_deref(),
        })?;
        let actual = compute_commit_digest(&RevisionDigestInput {
            parents: &self.parents,
            tree_digest: &self.tree_digest,
            author: &self.author,
            timestamp_epoch: self.timestamp_epoch,
            message: &self.message,
            git_oid: self.git_oid.as_deref(),
        });
        if actual != self.commit_digest {
            return Err(super::ModelError::CommitDigestMismatch {
                expected: self.commit_digest.clone(),
                actual,
            });
        }
        debug_assert_eq!(actual, self.commit_digest);
        debug_assert!(!self.author.is_empty());
        Ok(())
    }
}

struct CommitFields<'a> {
    author: &'a str,
    message: &'a str,
    git_oid: Option<&'a str>,
}

fn validate_commit_fields(fields: CommitFields<'_>) -> Result<(), super::ModelError> {
    let CommitFields {
        author,
        message,
        git_oid,
    } = fields;
    if author.is_empty() || author.bytes().any(|b| b == 0) {
        return Err(super::ModelError::InvalidIdentifier {
            kind: "author".to_string(),
            value: author.to_string(),
        });
    }
    if author.len() > super::MAX_AUTHOR_BYTES {
        return Err(super::ModelError::PayloadTooLarge {
            kind: "author".to_string(),
            actual: author.len(),
            max: super::MAX_AUTHOR_BYTES,
        });
    }
    if message.len() > super::MAX_MESSAGE_BYTES {
        return Err(super::ModelError::PayloadTooLarge {
            kind: "message".to_string(),
            actual: message.len(),
            max: super::MAX_MESSAGE_BYTES,
        });
    }
    if let Some(oid) = git_oid {
        super::validate_git_oid(oid)?;
    }
    debug_assert!(!author.is_empty() && author.len() <= super::MAX_AUTHOR_BYTES);
    debug_assert!(message.len() <= super::MAX_MESSAGE_BYTES);
    Ok(())
}

/// Computes the canonical BLAKE3 digest of a commit's fields.
#[must_use]
pub fn compute_commit_digest(input: &RevisionDigestInput<'_>) -> super::ContentDigest {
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
    let digest = super::ContentDigest::from_validated_hex(hasher.finalize().to_hex().as_str().to_string());
    debug_assert_eq!(digest.as_str().len(), 64);
    debug_assert!(!input.tree_digest.as_str().is_empty());
    digest
}
