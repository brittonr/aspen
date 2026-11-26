//! Typed refusals of the protocol kernel.
//!
//! Every refusal is deterministic: it depends only on the inputs. The `molten` shell reports a
//! [`ProtocolError`] as an invalid-harness failure carrying [`ProtocolError::message`], and
//! [`ProtocolError`]'s `Display` renders exactly what that failure renders, so diagnostics that
//! embed a refusal (and the receipts that carry those diagnostics) keep their canonical bytes.

pub type Result<T, E = ProtocolError> = core::result::Result<T, E>;

/// The prefix the shell's invalid-harness failure renders before its message.
pub const INVALID_ARTIFACT_PREFIX: &str = "invalid harness artifact";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    /// A protocol artifact, input, projection, or bound breaks an admitted rule.
    Artifact(String),
}

impl ProtocolError {
    pub fn artifact(message: impl Into<String>) -> Self {
        Self::Artifact(message.into())
    }

    /// The diagnostic the shell carries in its invalid-harness failure.
    pub fn message(&self) -> &str {
        match self {
            Self::Artifact(message) => message,
        }
    }

    /// Takes the diagnostic the shell carries in its invalid-harness failure.
    pub fn into_message(self) -> String {
        match self {
            Self::Artifact(message) => message,
        }
    }
}

impl core::fmt::Display for ProtocolError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{INVALID_ARTIFACT_PREFIX}: {}", self.message())
    }
}

impl core::error::Error for ProtocolError {}
