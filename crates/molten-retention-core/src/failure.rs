//! Typed kernel denials.
//!
//! `Display` renders the message the `molten` shell produced for the same denial before the
//! extraction, and [`molten_preserves_core::fault::Classified`] names its `Failure` class, so the
//! shell maps every denial back with `Failure::from_kernel`. Receipts embed the rendering of the
//! shell `Failure` in some diagnostics (`remote-clearance-tampered-response:<failure>`); kernel
//! code renders those with [`KernelError::failure_text`], which reproduces it byte for byte.

/// A retention artifact, input, or bound the kernel rejected.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum KernelError {
    /// A shared record-reader denial.
    View(molten_preserves_core::view::ViewError),
    /// A shared count-bound denial.
    Bound(molten_preserves_core::bounded::BoundError),
    /// A malformed or out-of-policy artifact or input (`Failure::InvalidHarness`).
    InvalidHarness(String),
}

impl KernelError {
    pub fn invalid_harness(message: impl Into<String>) -> Self {
        Self::InvalidHarness(message.into())
    }

    /// The rendering of the shell `Failure` this denial maps to.
    pub fn failure_text(&self) -> String {
        let prefix = match molten_preserves_core::fault::Classified::failure_kind(self) {
            molten_preserves_core::fault::FailureKind::InvalidHarness => "invalid harness artifact",
            molten_preserves_core::fault::FailureKind::Preserves => "preserves error",
        };
        format!("{prefix}: {self}")
    }
}

impl core::fmt::Display for KernelError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::View(error) => error.fmt(formatter),
            Self::Bound(error) => error.fmt(formatter),
            Self::InvalidHarness(message) => formatter.write_str(message),
        }
    }
}

impl core::error::Error for KernelError {}

impl molten_preserves_core::fault::Classified for KernelError {
    fn failure_kind(&self) -> molten_preserves_core::fault::FailureKind {
        match self {
            Self::View(error) => molten_preserves_core::fault::Classified::failure_kind(error),
            Self::Bound(error) => molten_preserves_core::fault::Classified::failure_kind(error),
            Self::InvalidHarness(_) => molten_preserves_core::fault::FailureKind::InvalidHarness,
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

/// A kernel step that reads through a [`crate::port::Store`] failed in the kernel or in the store
/// adapter. `Display` renders the shell `Failure` of either side, which `*-unreadable:`
/// diagnostics embed.
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PortError<E> {
    Kernel(KernelError),
    Store(E),
}

impl<E> From<KernelError> for PortError<E> {
    fn from(error: KernelError) -> Self {
        Self::Kernel(error)
    }
}

impl<E> From<molten_preserves_core::view::ViewError> for PortError<E> {
    fn from(error: molten_preserves_core::view::ViewError) -> Self {
        Self::Kernel(KernelError::View(error))
    }
}

impl<E> From<molten_preserves_core::bounded::BoundError> for PortError<E> {
    fn from(error: molten_preserves_core::bounded::BoundError) -> Self {
        Self::Kernel(KernelError::Bound(error))
    }
}

impl<E: core::fmt::Display> core::fmt::Display for PortError<E> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Kernel(error) => formatter.write_str(&error.failure_text()),
            Self::Store(error) => error.fmt(formatter),
        }
    }
}

impl<E: core::fmt::Debug + core::fmt::Display> core::error::Error for PortError<E> {}

pub type Result<T, E = KernelError> = core::result::Result<T, E>;
