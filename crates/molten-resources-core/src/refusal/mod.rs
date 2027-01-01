//! Typed reasons a resource input is refused.
//!
//! Every refusal is deterministic: it depends only on the inputs. `Display` renders the exact
//! message the `molten` shell produced before extraction, and `Classified` names its class, so the
//! shell converts a refusal with `Failure::from_kernel` without changing either. Every resource
//! refusal is an invalid-harness refusal.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod counts;
mod fields;
mod laws;
mod shapes;

pub use counts::*;
pub use fields::*;
pub use laws::*;
pub use shapes::*;

pub type Result<T, E = ResourceError> = core::result::Result<T, E>;

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ResourceError {
    /// A field is empty, too long, malformed, or not a canonical content ref.
    Field(FieldError),
    /// A resource-local count or bound check failed.
    Count(CountError),
    /// A shared bounded collection refused to grow.
    Bound(molten_preserves_core::bounded::BoundError),
    /// A canonical resource record does not have the expected shape.
    Decode(DecodeError),
    /// A well-formed input breaks a resource law (generation, cursor, selector, placement).
    Denied(Denial),
}

impl core::fmt::Display for ResourceError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Field(error) => core::fmt::Display::fmt(error, formatter),
            Self::Count(error) => core::fmt::Display::fmt(error, formatter),
            Self::Bound(error) => core::fmt::Display::fmt(error, formatter),
            Self::Decode(error) => core::fmt::Display::fmt(error, formatter),
            Self::Denied(error) => core::fmt::Display::fmt(error, formatter),
        }
    }
}

/// No `source`: `Display` already carries any nested diagnostic, as the shell's message did.
impl core::error::Error for ResourceError {}

impl molten_preserves_core::fault::Classified for ResourceError {
    fn failure_kind(&self) -> molten_preserves_core::fault::FailureKind {
        molten_preserves_core::fault::FailureKind::InvalidHarness
    }
}

impl From<FieldError> for ResourceError {
    fn from(error: FieldError) -> Self {
        Self::Field(error)
    }
}

impl From<CountError> for ResourceError {
    fn from(error: CountError) -> Self {
        Self::Count(error)
    }
}

impl From<molten_preserves_core::bounded::BoundError> for ResourceError {
    fn from(error: molten_preserves_core::bounded::BoundError) -> Self {
        Self::Bound(error)
    }
}

impl From<DecodeError> for ResourceError {
    fn from(error: DecodeError) -> Self {
        Self::Decode(error)
    }
}

impl From<Denial> for ResourceError {
    fn from(error: Denial) -> Self {
        Self::Denied(error)
    }
}
