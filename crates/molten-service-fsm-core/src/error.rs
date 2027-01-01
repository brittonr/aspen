//! The typed denials of the service FSM kernel.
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

/// Why the service FSM kernel denied an input.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ServiceFsmError {
    /// A record reader denial.
    View(molten_preserves_core::view::ViewError),
    /// A collection or count bound denial.
    Bound(molten_preserves_core::bounded::BoundError),
    /// A dataspace kernel denial, kept with its own class and message.
    Dataspace(molten_dataspace_core::denial::DataspaceError),
    /// A string that is not a canonical `blake3:` content reference.
    ContentRef {
        value: String,
        error: molten_preserves_core::identity::RefError,
    },
    /// A service manifest, demand, status, supervisor, link, monitor, restart or receipt record.
    Records(String),
    /// A worker runtime suite, run, report or replay.
    Runtime(String),
    /// A supervision suite, owned-state record, report, replay or gate.
    Supervision(String),
    /// A node service FSM state, event or transition.
    NodeFsm(String),
    /// A node config or adapter binding.
    NodeConfig(String),
    /// A node profile resolution.
    NodeProfile(String),
    /// A lifecycle transition, receipt, cleanup, supervisor decision or projection.
    Lifecycle(String),
    /// Bytes or values no Preserves codec accepts.
    Malformed(String),
}

impl ServiceFsmError {
    /// The message the shell's `Failure` renders, prefix included. Some shell messages nested a
    /// rendered failure inside their own text, so the kernel reproduces it byte for byte.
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
    molten_preserves_core::identity::validate_ref(value).map_err(|error| ServiceFsmError::ContentRef {
        value: value.to_string(),
        error,
    })
}

impl core::fmt::Display for ServiceFsmError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::View(error) => core::fmt::Display::fmt(error, formatter),
            Self::Bound(error) => core::fmt::Display::fmt(error, formatter),
            Self::Dataspace(error) => core::fmt::Display::fmt(error, formatter),
            Self::ContentRef { value, error } => write!(formatter, "{error}, got {value}"),
            Self::Records(message)
            | Self::Runtime(message)
            | Self::Supervision(message)
            | Self::NodeFsm(message)
            | Self::NodeConfig(message)
            | Self::NodeProfile(message)
            | Self::Lifecycle(message)
            | Self::Malformed(message) => formatter.write_str(message),
        }
    }
}

impl core::error::Error for ServiceFsmError {}

impl Classified for ServiceFsmError {
    fn failure_kind(&self) -> FailureKind {
        match self {
            Self::View(error) => error.failure_kind(),
            Self::Bound(error) => error.failure_kind(),
            Self::Dataspace(error) => error.failure_kind(),
            Self::Malformed(_) => FailureKind::Preserves,
            Self::ContentRef { .. }
            | Self::Records(_)
            | Self::Runtime(_)
            | Self::Supervision(_)
            | Self::NodeFsm(_)
            | Self::NodeConfig(_)
            | Self::NodeProfile(_)
            | Self::Lifecycle(_) => FailureKind::InvalidHarness,
        }
    }
}

impl From<molten_preserves_core::view::ViewError> for ServiceFsmError {
    fn from(error: molten_preserves_core::view::ViewError) -> Self {
        Self::View(error)
    }
}

impl From<molten_preserves_core::bounded::BoundError> for ServiceFsmError {
    fn from(error: molten_preserves_core::bounded::BoundError) -> Self {
        Self::Bound(error)
    }
}

impl From<molten_dataspace_core::denial::DataspaceError> for ServiceFsmError {
    fn from(error: molten_dataspace_core::denial::DataspaceError) -> Self {
        Self::Dataspace(error)
    }
}

pub type Result<T, E = ServiceFsmError> = core::result::Result<T, E>;

#[cfg(test)]
mod tests {
    use super::*;

    // r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
    #[test]
    fn shell_display_renders_the_shell_failure_prefix_for_each_class() {
        let invalid = ServiceFsmError::Lifecycle("lifecycle transition denied".into());
        let malformed = ServiceFsmError::Malformed("malformed packed Preserves input: truncated".into());
        assert_eq!(invalid.shell_display(), "invalid harness artifact: lifecycle transition denied");
        assert_eq!(malformed.shell_display(), "preserves error: malformed packed Preserves input: truncated");
        assert_eq!(invalid.to_string(), "lifecycle transition denied");
    }

    // r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
    #[test]
    fn content_refs_deny_with_the_shell_message_and_class() {
        assert_eq!(validate_content_ref(&format!("blake3:{}", "0".repeat(64))), Ok(()));
        let error = validate_content_ref("blake3:short").expect_err("short ref denied");
        assert_eq!(error.failure_kind(), FailureKind::InvalidHarness);
        assert!(error.to_string().ends_with(", got blake3:short"));
    }
}
