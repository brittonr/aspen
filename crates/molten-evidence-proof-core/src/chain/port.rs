//! The content-addressed artifact store port the chain walkers read and append through.
//!
//! The `molten` shell binds the local ledger; tests bind an in-memory map. Store failures keep
//! their own type, so the shell's failure class (I/O, storage) survives a chain operation.

/// One stored artifact: its canonical content ref and its kind label (the record label).
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainArtifactEntry {
    pub artifact_ref: String,
    pub artifact_kind: String,
}

/// An immutable, content-addressed artifact store.
pub trait ChainArtifactStore {
    type Error: core::fmt::Display;

    /// Reads the artifact stored under `artifact_ref`, verified against its content ref.
    fn read(&self, artifact_ref: &str) -> Result<molten_preserves_core::model::PackedValue, Self::Error>;

    /// Confirms the artifact under `artifact_ref` is stored and verified against its content ref,
    /// failing wherever [`read`](Self::read) would fail, without building its value.
    fn probe(&self, artifact_ref: &str) -> Result<(), Self::Error>;

    /// Stores `value` idempotently and returns the content ref it is stored under.
    fn import(&mut self, value: &molten_preserves_core::model::PackedValue) -> Result<String, Self::Error>;

    /// Lists every stored artifact.
    fn list(&self) -> Result<Vec<ChainArtifactEntry>, Self::Error>;
}

/// A refusal of a chain operation: either the kernel's own refusal or the store's failure.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ChainError<E> {
    Evidence(crate::denial::KernelError),
    Store(E),
}

impl<E> From<crate::denial::KernelError> for ChainError<E> {
    fn from(error: crate::denial::KernelError) -> Self {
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

/// The result of a chain operation over store `S`.
pub type ChainResult<T, S> = Result<T, ChainError<<S as ChainArtifactStore>::Error>>;

/// Reads `artifact_ref`, keeping a store failure as [`ChainError::Store`].
pub(super) fn read<S: ChainArtifactStore>(
    store: &S,
    artifact_ref: &str,
) -> ChainResult<molten_preserves_core::model::PackedValue, S> {
    store.read(artifact_ref).map_err(ChainError::Store)
}

/// Probes `artifact_ref`, keeping a store failure as [`ChainError::Store`].
pub(super) fn probe<S: ChainArtifactStore>(store: &S, artifact_ref: &str) -> ChainResult<(), S> {
    store.probe(artifact_ref).map_err(ChainError::Store)
}

/// Expected canonical ref and artifact label for a verified store import.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ExpectedImport<'a> {
    pub(super) expected_ref: &'a str,
    pub(super) what: &'a str,
}

/// Imports `value` and refuses when the store files it under any ref but `expected.expected_ref`.
pub(super) fn import_expecting<S: ChainArtifactStore>(
    store: &mut S,
    value: &molten_preserves_core::model::PackedValue,
    expected: ExpectedImport<'_>,
) -> ChainResult<(), S> {
    let imported_ref = store.import(value).map_err(ChainError::Store)?;
    if imported_ref == expected.expected_ref {
        return Ok(());
    }
    Err(ChainError::Evidence(crate::denial::KernelError::invalid(format!(
        "imported {} ref mismatch: got {imported_ref}, expected {}",
        expected.what, expected.expected_ref
    ))))
}
