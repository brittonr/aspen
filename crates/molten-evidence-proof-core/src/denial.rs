//! The kernel's typed refusals.
//!
//! Every refusal keeps the class the `molten` shell reports: an invalid artifact is the shell's
//! `InvalidHarness` failure (through [`Classified`]) and a divergence is its `HarnessDivergence`.
//! `Display` renders the shell failure's message; [`EvidenceError::nested`] renders the shell
//! failure's full `Display`, for diagnostics that embed one refusal inside another exactly as the
//! shell did before the kernel was extracted.

use molten_preserves_core::fault::Classified;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// A refusal of the evidence and proof kernels.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EvidenceError {
    /// A malformed, unbound or policy-violating evidence artifact.
    Invalid(String),
    /// A typed divergence between the expected and the observed decision.
    Divergence(Divergence),
}

/// The fields of a typed divergence, mirroring the shell's `HarnessDivergence`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Divergence {
    pub kind: String,
    pub step: Option<u64>,
    pub expected: String,
    pub actual: String,
    pub detail: String,
}

impl EvidenceError {
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::Invalid(message.into())
    }

    /// The shell failure's full `Display`, as a diagnostic that nests this refusal renders it.
    pub fn nested(&self) -> String {
        match self {
            Self::Invalid(message) => {
                format!("{}{message}", molten_preserves_core::view::NESTED_INVALID_HARNESS_PREFIX)
            }
            Self::Divergence(_) => self.to_string(),
        }
    }
}

impl core::fmt::Display for EvidenceError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Invalid(message) => formatter.write_str(message),
            Self::Divergence(divergence) => match divergence.step {
                Some(step) => write!(
                    formatter,
                    "divergence kind={} step={step} expected={} actual={} detail={}",
                    divergence.kind, divergence.expected, divergence.actual, divergence.detail
                ),
                None => write!(
                    formatter,
                    "divergence kind={} expected={} actual={} detail={}",
                    divergence.kind, divergence.expected, divergence.actual, divergence.detail
                ),
            },
        }
    }
}

impl core::error::Error for EvidenceError {}

/// Invalid artifacts are `InvalidHarness`. A divergence has no `FailureKind`; the shell converts it
/// to `HarnessDivergence` before this class is consulted, and reports it as invalid otherwise.
impl Classified for EvidenceError {
    fn failure_kind(&self) -> molten_preserves_core::fault::FailureKind {
        molten_preserves_core::fault::FailureKind::InvalidHarness
    }
}

impl From<molten_preserves_core::view::ViewError> for EvidenceError {
    fn from(error: molten_preserves_core::view::ViewError) -> Self {
        Self::Invalid(error.to_string())
    }
}

impl From<molten_preserves_core::bounded::BoundError> for EvidenceError {
    fn from(error: molten_preserves_core::bounded::BoundError) -> Self {
        Self::Invalid(error.to_string())
    }
}

/// The kernel result.
pub type Result<T, E = EvidenceError> = core::result::Result<T, E>;
