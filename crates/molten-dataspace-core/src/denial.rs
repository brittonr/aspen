//! The typed denials of the dataspace kernel.
//!
//! Every variant renders the message the `molten` shell produced before the extraction, and
//! [`Classified`] names its shell failure class, so `Failure::from_kernel` restores the exact
//! `Failure` the shell used to return.

use molten_preserves_core::fault::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The `Display` of the shell's `Failure::Preserves`.
pub const NESTED_PRESERVES_PREFIX: &str = "preserves error: ";

/// Why the dataspace kernel denied an input.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum DataspaceError {
    /// A record reader denial.
    View(molten_preserves_core::view::ViewError),
    /// A collection or count bound denial.
    Bound(molten_preserves_core::bounded::BoundError),
    /// A strict canonical decode failure, with the rail's shared class and message: malformed bytes
    /// are `Preserves` failures, non-canonical or over-limit bytes are denials.
    Decode(molten_preserves_core::reader::failure::StrictDecodeError),
    /// A runtime snapshot that cannot be restored.
    Snapshot(String),
    /// A facet operation outside the facet tree's rules.
    Facet(String),
    /// A recorded or live effect outside its admitted range or counters.
    Effect(String),
    /// A turn that cannot commit.
    Turn(String),
    /// A routing pattern outside the admitted subset.
    Pattern(String),
    /// An envelope or one of its checked fields.
    Envelope(String),
    /// A string that is not a canonical `blake3:` content reference.
    ContentRef {
        value: String,
        error: molten_preserves_core::identity::RefError,
    },
    /// A service demand record.
    Demand(String),
    /// A predicate input or receipt label.
    Predicate(String),
}

impl DataspaceError {
    /// The message the shell's `Failure` renders, prefix included. Some texts the shell hashed into
    /// canonical values embedded that rendering, so the kernel reproduces it byte for byte.
    pub fn shell_display(&self) -> String {
        let prefix = match self.failure_kind() {
            FailureKind::InvalidHarness => molten_preserves_core::view::NESTED_INVALID_HARNESS_PREFIX,
            FailureKind::Preserves => NESTED_PRESERVES_PREFIX,
        };
        format!("{prefix}{self}")
    }
}

/// Validates a canonical `blake3:` content reference, denying with the shell's message.
pub fn validate_content_ref(value: &str) -> Result<()> {
    molten_preserves_core::identity::validate_ref(value).map_err(|error| DataspaceError::ContentRef {
        value: value.to_string(),
        error,
    })
}

impl core::fmt::Display for DataspaceError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::View(error) => core::fmt::Display::fmt(error, formatter),
            Self::Decode(error) => core::fmt::Display::fmt(error, formatter),
            Self::Bound(error) => core::fmt::Display::fmt(error, formatter),
            Self::ContentRef { value, error } => write!(formatter, "{error}, got {value}"),
            Self::Snapshot(message)
            | Self::Facet(message)
            | Self::Effect(message)
            | Self::Turn(message)
            | Self::Pattern(message)
            | Self::Envelope(message)
            | Self::Demand(message)
            | Self::Predicate(message) => formatter.write_str(message),
        }
    }
}

impl core::error::Error for DataspaceError {}

impl Classified for DataspaceError {
    fn failure_kind(&self) -> FailureKind {
        match self {
            Self::View(error) => error.failure_kind(),
            Self::Bound(error) => error.failure_kind(),
            Self::Decode(error) => error.failure_kind(),
            Self::Snapshot(_)
            | Self::Facet(_)
            | Self::Effect(_)
            | Self::Turn(_)
            | Self::Pattern(_)
            | Self::Envelope(_)
            | Self::ContentRef { .. }
            | Self::Demand(_)
            | Self::Predicate(_) => FailureKind::InvalidHarness,
        }
    }
}

impl From<molten_preserves_core::view::ViewError> for DataspaceError {
    fn from(error: molten_preserves_core::view::ViewError) -> Self {
        Self::View(error)
    }
}

impl From<molten_preserves_core::bounded::BoundError> for DataspaceError {
    fn from(error: molten_preserves_core::bounded::BoundError) -> Self {
        Self::Bound(error)
    }
}

pub type Result<T, E = DataspaceError> = core::result::Result<T, E>;

#[cfg(test)]
mod tests {
    use super::*;

    // r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
    #[test]
    fn shell_display_renders_the_shell_failure_prefix_for_each_class() {
        let invalid = DataspaceError::Facet("runtime facet bound exceeded".into());
        let truncated = molten_preserves_core::reader::failure::DecodeError::Truncated;
        let malformed = DataspaceError::Decode(truncated.into());
        assert_eq!(invalid.shell_display(), "invalid harness artifact: runtime facet bound exceeded");
        assert_eq!(
            malformed.shell_display(),
            "preserves error: malformed packed Preserves input: packed input ends inside a value"
        );
        assert_eq!(invalid.to_string(), "runtime facet bound exceeded");
    }
}
