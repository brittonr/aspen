//! Canonical VCS model error enum and validated lowercase 64-hex BLAKE3 [`VcsDigest`].

use alloc::string::String;
use alloc::string::ToString;
use core::fmt;

use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use serde::Serializer;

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
    pub(super) const fn from_validated_hex(raw: String) -> Self {
        Self(raw)
    }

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
