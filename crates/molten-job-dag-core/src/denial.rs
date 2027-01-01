//! Typed refusals of the job DAG kernel.
//!
//! Every refusal is deterministic: it depends only on the inputs. `Display` is the message the
//! `molten` shell reported before the kernel existed, and
//! [`molten_preserves_core::fault::Classified`] names its shell failure class, so the shell maps a
//! refusal back with `Failure::from_kernel`. Receipts that embed a refusal in a diagnostic render
//! it as the shell rendered its failure, through [`WorkflowError::rendered`], so their canonical
//! bytes do not change.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub type Result<T, E = WorkflowError> = core::result::Result<T, E>;

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum WorkflowError {
    /// A job record, graph, request, bound, or admission input breaks an admitted rule.
    Rejected(String),
}

impl WorkflowError {
    pub fn rejected(message: impl Into<String>) -> Self {
        Self::Rejected(message.into())
    }

    /// The refusal as the shell's invalid-harness failure renders it inside another diagnostic.
    pub fn rendered(&self) -> String {
        format!("{}{self}", molten_preserves_core::view::NESTED_INVALID_HARNESS_PREFIX)
    }
}

impl core::fmt::Display for WorkflowError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Rejected(message) => formatter.write_str(message),
        }
    }
}

/// No `source`: the message already carries any nested diagnostic, as the shell's message did.
impl core::error::Error for WorkflowError {}

impl molten_preserves_core::fault::Classified for WorkflowError {
    fn failure_kind(&self) -> molten_preserves_core::fault::FailureKind {
        match self {
            Self::Rejected(_) => molten_preserves_core::fault::FailureKind::InvalidHarness,
        }
    }
}

impl From<molten_preserves_core::view::ViewError> for WorkflowError {
    fn from(error: molten_preserves_core::view::ViewError) -> Self {
        Self::Rejected(error.to_string())
    }
}
