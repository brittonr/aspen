//! Typed kernel denials.
//!
//! `Display` renders the message the `molten` shell produced for the same denial before the
//! extraction, and [`molten_preserves_core::fault::Classified`] names its `Failure` class, so the
//! shell maps every denial back with `Failure::from_kernel`. Diagnostics that embed a denial render
//! it as the shell rendered its failure, through [`KernelError::failure_text`], so the receipts
//! that carry them keep their canonical bytes. Denials of the retention, evidence-proof, and
//! protocol-session kernels this crate calls keep their class and message when they cross in.

use molten_preserves_core::fault::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub type Result<T, E = KernelError> = core::result::Result<T, E>;

/// A catalog, upgrade, plugin, secret, or peer artifact, input, or bound the kernel rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum KernelError {
    /// A shared record-reader denial.
    View(molten_preserves_core::view::ViewError),
    /// A shared count-bound denial.
    Bound(molten_preserves_core::bounded::BoundError),
    /// A malformed or out-of-policy artifact or input (`Failure::InvalidHarness`).
    InvalidHarness(String),
    /// Bytes or values no Preserves codec accepts (`Failure::Preserves`).
    Preserves(String),
}

impl KernelError {
    pub fn invalid_harness(message: impl Into<String>) -> Self {
        Self::InvalidHarness(message.into())
    }

    pub fn preserves(message: impl Into<String>) -> Self {
        Self::Preserves(message.into())
    }

    /// The denial a classified error of another kernel maps to, keeping its class and message.
    pub fn from_classified(error: &impl Classified) -> Self {
        let message = error.to_string();
        match error.failure_kind() {
            FailureKind::InvalidHarness => Self::InvalidHarness(message),
            FailureKind::Preserves => Self::Preserves(message),
        }
    }

    /// The rendering of the shell `Failure` this denial maps to.
    pub fn failure_text(&self) -> String {
        let prefix = match self.failure_kind() {
            FailureKind::InvalidHarness => "invalid harness artifact",
            FailureKind::Preserves => "preserves error",
        };
        format!("{prefix}: {self}")
    }
}

impl core::fmt::Display for KernelError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::View(error) => error.fmt(formatter),
            Self::Bound(error) => error.fmt(formatter),
            Self::InvalidHarness(message) | Self::Preserves(message) => formatter.write_str(message),
        }
    }
}

impl core::error::Error for KernelError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::View(error) => Some(error),
            Self::Bound(error) => Some(error),
            Self::InvalidHarness(_) | Self::Preserves(_) => None,
        }
    }
}

impl Classified for KernelError {
    fn failure_kind(&self) -> FailureKind {
        match self {
            Self::View(error) => error.failure_kind(),
            Self::Bound(error) => error.failure_kind(),
            Self::InvalidHarness(_) => FailureKind::InvalidHarness,
            Self::Preserves(_) => FailureKind::Preserves,
        }
    }
}

impl From<molten_preserves_core::view::ViewError> for KernelError {
    fn from(error: molten_preserves_core::view::ViewError) -> Self {
        Self::View(error)
    }
}

impl From<molten_preserves_core::bounded::BoundError> for KernelError {
    fn from(error: molten_preserves_core::bounded::BoundError) -> Self {
        Self::Bound(error)
    }
}

impl From<molten_retention_core::failure::KernelError> for KernelError {
    fn from(error: molten_retention_core::failure::KernelError) -> Self {
        Self::from_classified(&error)
    }
}

impl From<molten_evidence_proof_core::denial::EvidenceError> for KernelError {
    fn from(error: molten_evidence_proof_core::denial::EvidenceError) -> Self {
        Self::from_classified(&error)
    }
}

impl From<molten_protocol_session_core::denial::ProtocolError> for KernelError {
    fn from(error: molten_protocol_session_core::denial::ProtocolError) -> Self {
        Self::from_classified(&error)
    }
}
