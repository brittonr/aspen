//! The content-addressed artifact store port the chain walkers read and append through.
//!
//! The `molten` shell binds the local ledger; tests bind an in-memory map. Store failures keep
//! their own type, so the shell's failure class (I/O, storage) survives a chain operation.

use molten_preserves_core::model::PackedValue;

use crate::error::EvidenceError;

/// One stored artifact: its canonical content ref and its kind label (the record label).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainArtifactEntry {
    pub artifact_ref: String,
    pub artifact_kind: String,
}

/// An immutable, content-addressed artifact store.
pub trait ChainArtifactStore {
    type Error: core::fmt::Display;

    /// Reads the artifact stored under `artifact_ref`, verified against its content ref.
    fn read(&self, artifact_ref: &str) -> Result<PackedValue, Self::Error>;

    /// Stores `value` idempotently and returns the content ref it is stored under.
    fn import(&mut self, value: &PackedValue) -> Result<String, Self::Error>;

    /// Lists every stored artifact.
    fn list(&self) -> Result<Vec<ChainArtifactEntry>, Self::Error>;
}

/// A refusal of a chain operation: either the kernel's own refusal or the store's failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChainError<E> {
    Evidence(EvidenceError),
    Store(E),
}

impl<E> From<EvidenceError> for ChainError<E> {
    fn from(error: EvidenceError) -> Self {
        Self::Evidence(error)
    }
}

impl<E: core::fmt::Display> core::fmt::Display for ChainError<E> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Evidence(error) => error.fmt(formatter),
            Self::Store(error) => error.fmt(formatter),
        }
    }
}

impl<E: core::fmt::Debug + core::fmt::Display> core::error::Error for ChainError<E> {}
