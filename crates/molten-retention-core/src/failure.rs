//! Typed kernel denials.
//!
//! `Display` renders the message the `molten` shell produced for the same denial before the
//! extraction; the shell maps each variant back to the `Failure` class it belonged to.

/// A retention artifact, input, or bound the kernel rejected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KernelError {
    /// A malformed or out-of-policy artifact, input, or bound (`Failure::InvalidHarness`).
    InvalidHarness(String),
}

impl KernelError {
    pub fn invalid_harness(message: impl Into<String>) -> Self {
        Self::InvalidHarness(message.into())
    }
}

impl core::fmt::Display for KernelError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidHarness(message) => formatter.write_str(message),
        }
    }
}

impl core::error::Error for KernelError {}

/// A kernel step that reads through a [`crate::port::Store`] failed either in the kernel or in the
/// store adapter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortError<E> {
    Kernel(KernelError),
    Store(E),
}

impl<E> From<KernelError> for PortError<E> {
    fn from(error: KernelError) -> Self {
        Self::Kernel(error)
    }
}

impl<E: core::fmt::Display> core::fmt::Display for PortError<E> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Kernel(error) => error.fmt(formatter),
            Self::Store(error) => error.fmt(formatter),
        }
    }
}

impl<E: core::fmt::Debug + core::fmt::Display> core::error::Error for PortError<E> {}

pub type Result<T, E = KernelError> = core::result::Result<T, E>;
