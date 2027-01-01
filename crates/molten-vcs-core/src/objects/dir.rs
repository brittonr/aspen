//! Content-addressed file blobs, canonical file modes, and sorted Merkle trees.

use alloc::string::ToString;

/// Canonical file mode for a [`VcsTreeEntry`].
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(Hash)]
#[derive(Ord)]
#[derive(PartialEq)]
#[derive(PartialOrd)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[octet::sealed_enum]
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
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct VcsBlob {
    pub digest: super::VcsDigest,
    pub size_bytes: u64,
    pub bytes: alloc::vec::Vec<u8>,
}

impl VcsBlob {
    /// Constructs a [`VcsBlob`] and computes its canonical BLAKE3 digest.
    #[must_use]
    pub fn from_bytes(bytes: alloc::vec::Vec<u8>) -> Self {
        let digest = super::VcsDigest::of_bytes(&bytes);
        let size_bytes = bytes.len() as u64;
        Self {
            digest,
            size_bytes,
            bytes,
        }
    }

    /// Verifies that the stored bytes match `self.digest` and `self.size_bytes`.
    pub fn verify(&self) -> Result<(), super::VcsModelError> {
        let actual = super::VcsDigest::of_bytes(&self.bytes);
        if actual != self.digest {
            return Err(super::VcsModelError::BlobDigestMismatch {
                expected: self.digest.clone(),
                actual,
            });
        }
        if self.size_bytes != self.bytes.len() as u64 {
            return Err(super::VcsModelError::Serialization {
                message: alloc::format!(
                    "blob size mismatch: metadata {} != actual {}",
                    self.size_bytes,
                    self.bytes.len()
                ),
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
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct VcsTreeEntry {
    pub path: alloc::string::String,
    pub blob_digest: super::VcsDigest,
    pub mode: VcsFileMode,
    pub size_bytes: u64,
}

impl VcsTreeEntry {
    /// Constructs a [`VcsTreeEntry`] after validating its relative path.
    pub fn new(
        path: alloc::string::String,
        blob_digest: super::VcsDigest,
        mode: VcsFileMode,
        size_bytes: u64,
    ) -> Result<Self, super::VcsModelError> {
        super::validate_relative_path(&path)?;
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
pub fn compute_tree_digest(entries: &[VcsTreeEntry]) -> Result<super::VcsDigest, super::VcsModelError> {
    if entries.len() > super::MAX_TREE_ENTRIES {
        return Err(super::VcsModelError::PayloadTooLarge {
            kind: "tree_entries".to_string(),
            actual: entries.len(),
            max: super::MAX_TREE_ENTRIES,
        });
    }
    let mut sorted: alloc::vec::Vec<&VcsTreeEntry> = alloc::vec::Vec::with_capacity(entries.len());
    for entry in entries {
        super::validate_relative_path(&entry.path)?;
        sorted.push(entry);
    }
    sorted.sort_by(|a, b| a.path.cmp(&b.path));

    let mut seen = alloc::collections::BTreeSet::new();
    let mut hasher = blake3::Hasher::new();
    hasher.update(super::VCS_TREE_DOMAIN);
    hasher.update(&(sorted.len() as u64).to_le_bytes());

    for entry in sorted {
        if !seen.insert(entry.path.as_str()) {
            return Err(super::VcsModelError::DuplicateTreePath {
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

    Ok(super::VcsDigest::from_validated_hex(hasher.finalize().to_hex().as_str().to_string()))
}

/// Canonical, sorted, duplicate-free Merkle tree of [`VcsTreeEntry`] records.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct VcsTree {
    pub entries: alloc::vec::Vec<VcsTreeEntry>,
    pub digest: super::VcsDigest,
}

impl VcsTree {
    /// Builds a canonical [`VcsTree`] by validating, sorting, deduplicating, and digesting
    /// `entries`.
    pub fn from_entries(mut entries: alloc::vec::Vec<VcsTreeEntry>) -> Result<Self, super::VcsModelError> {
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        let digest = compute_tree_digest(&entries)?;
        Ok(Self { entries, digest })
    }

    /// Re-verifies every entry path, sort order, uniqueness, and canonical tree digest.
    pub fn verify(&self) -> Result<(), super::VcsModelError> {
        for window in self.entries.windows(2) {
            if let [left, right] = window
                && left.path >= right.path
            {
                if left.path == right.path {
                    return Err(super::VcsModelError::DuplicateTreePath {
                        path: right.path.clone(),
                    });
                }
                return Err(super::VcsModelError::InvalidPath {
                    path: right.path.clone(),
                    reason: "tree entries are not canonically sorted".to_string(),
                });
            }
        }
        let actual = compute_tree_digest(&self.entries)?;
        if actual != self.digest {
            return Err(super::VcsModelError::TreeDigestMismatch {
                expected: self.digest.clone(),
                actual,
            });
        }
        Ok(())
    }
}
