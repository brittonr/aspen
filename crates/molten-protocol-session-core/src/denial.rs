//! Typed refusals of the protocol kernel.
//!
//! Every refusal is deterministic: it depends only on the inputs. `Display` is the message the
//! `molten` shell reported before the kernel existed, and
//! [`molten_preserves_core::fault::Classified`] names its shell failure class, so the shell maps a
//! refusal back with `Failure::from_kernel`. Diagnostics that embed a refusal render it as the
//! shell rendered its failure, through [`ProtocolError::rendered`], so the receipts that carry them
//! keep their canonical bytes.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub type Result<T, E = ProtocolError> = core::result::Result<T, E>;

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ProtocolError {
    /// A protocol artifact, input, projection, or bound breaks an admitted rule.
    Artifact(String),
    /// A shared count bound denied a collection.
    Bound(molten_preserves_core::bounded::BoundError),
}

impl ProtocolError {
    pub fn artifact(message: impl Into<String>) -> Self {
        Self::Artifact(message.into())
    }

    /// The refusal as the shell's invalid-harness failure renders it inside another diagnostic.
    pub fn rendered(&self) -> String {
        format!("{}{self}", molten_preserves_core::view::NESTED_INVALID_HARNESS_PREFIX)
    }
}

impl core::fmt::Display for ProtocolError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Artifact(message) => formatter.write_str(message),
            Self::Bound(error) => write!(formatter, "{error}"),
        }
    }
}

impl core::error::Error for ProtocolError {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Artifact(_) => None,
            Self::Bound(error) => Some(error),
        }
    }
}

impl molten_preserves_core::fault::Classified for ProtocolError {
    fn failure_kind(&self) -> molten_preserves_core::fault::FailureKind {
        match self {
            Self::Artifact(_) => molten_preserves_core::fault::FailureKind::InvalidHarness,
            Self::Bound(error) => molten_preserves_core::fault::Classified::failure_kind(error),
        }
    }
}

impl From<molten_preserves_core::bounded::BoundError> for ProtocolError {
    fn from(error: molten_preserves_core::bounded::BoundError) -> Self {
        Self::Bound(error)
    }
}
