//! Structured errors raised at runtime adapter boundaries (Iroh, Wasmtime, Steel, Basalt).

/// The class of a runtime boundary failure.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeErrorCategory {
    InvalidInput,
    DeniedOperation,
    AdapterUnavailable,
    PersistenceFailure,
}

/// A runtime boundary failure naming the boundary that raised it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RuntimeBoundaryError {
    InvalidInput { boundary: &'static str, message: String },
    DeniedOperation { boundary: &'static str, message: String },
    AdapterUnavailable { boundary: &'static str, message: String },
    PersistenceFailure { boundary: &'static str, message: String },
}

impl RuntimeBoundaryError {
    pub fn invalid_input(boundary: &'static str, message: impl Into<String>) -> Self {
        Self::InvalidInput {
            boundary,
            message: message.into(),
        }
    }

    pub fn denied_operation(boundary: &'static str, message: impl Into<String>) -> Self {
        Self::DeniedOperation {
            boundary,
            message: message.into(),
        }
    }

    pub fn adapter_unavailable(boundary: &'static str, message: impl Into<String>) -> Self {
        Self::AdapterUnavailable {
            boundary,
            message: message.into(),
        }
    }

    pub fn persistence_failure(boundary: &'static str, message: impl Into<String>) -> Self {
        Self::PersistenceFailure {
            boundary,
            message: message.into(),
        }
    }

    pub fn category(&self) -> RuntimeErrorCategory {
        match self {
            Self::InvalidInput { .. } => RuntimeErrorCategory::InvalidInput,
            Self::DeniedOperation { .. } => RuntimeErrorCategory::DeniedOperation,
            Self::AdapterUnavailable { .. } => RuntimeErrorCategory::AdapterUnavailable,
            Self::PersistenceFailure { .. } => RuntimeErrorCategory::PersistenceFailure,
        }
    }

    pub fn boundary(&self) -> &'static str {
        match self {
            Self::InvalidInput { boundary, .. }
            | Self::DeniedOperation { boundary, .. }
            | Self::AdapterUnavailable { boundary, .. }
            | Self::PersistenceFailure { boundary, .. } => boundary,
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::InvalidInput { message, .. }
            | Self::DeniedOperation { message, .. }
            | Self::AdapterUnavailable { message, .. }
            | Self::PersistenceFailure { message, .. } => message,
        }
    }

    const fn display_prefix(&self) -> &'static str {
        match self {
            Self::InvalidInput { .. } => "invalid runtime input",
            Self::DeniedOperation { .. } => "runtime operation denied",
            Self::AdapterUnavailable { .. } => "runtime adapter unavailable",
            Self::PersistenceFailure { .. } => "runtime persistence failure",
        }
    }
}

impl core::fmt::Display for RuntimeBoundaryError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{} at {}: {}", self.display_prefix(), self.boundary(), self.message())
    }
}

impl core::error::Error for RuntimeBoundaryError {}

#[cfg(test)]
mod tests {
    use super::*;

    // r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
    #[test]
    fn runtime_boundary_errors_are_structured_by_category() {
        let invalid = RuntimeBoundaryError::invalid_input("envelope", "bad subject");
        let denied = RuntimeBoundaryError::denied_operation("policy", "missing send capability");
        let adapter = RuntimeBoundaryError::adapter_unavailable("iroh-gossip", "not connected");
        let persistence = RuntimeBoundaryError::persistence_failure("redb", "write failed");

        assert_eq!(invalid.category(), RuntimeErrorCategory::InvalidInput);
        assert_eq!(denied.category(), RuntimeErrorCategory::DeniedOperation);
        assert_eq!(adapter.category(), RuntimeErrorCategory::AdapterUnavailable);
        assert_eq!(persistence.category(), RuntimeErrorCategory::PersistenceFailure);
        assert_eq!(invalid.boundary(), "envelope");
    }

    // r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
    #[test]
    fn runtime_boundary_errors_render_the_snafu_era_messages() {
        let cases = [
            (
                RuntimeBoundaryError::invalid_input("envelope", "bad subject"),
                "invalid runtime input at envelope: bad subject",
            ),
            (
                RuntimeBoundaryError::denied_operation("policy", "missing send capability"),
                "runtime operation denied at policy: missing send capability",
            ),
            (
                RuntimeBoundaryError::adapter_unavailable("iroh-gossip", "not connected"),
                "runtime adapter unavailable at iroh-gossip: not connected",
            ),
            (
                RuntimeBoundaryError::persistence_failure("redb", "write failed"),
                "runtime persistence failure at redb: write failed",
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(error.to_string(), expected);
        }
        assert_ne!(
            RuntimeBoundaryError::invalid_input("envelope", "x").to_string(),
            "runtime operation denied at envelope: x"
        );
    }
}
