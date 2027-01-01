//! Application-owned failure vocabulary for external fabric capabilities.

/// Infrastructure failures that can cross a maintained fabric port boundary.
// r[impl molten.modularity.fabric_boundary.errors]
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum BoundaryError {
    CapabilityUnavailable { message: String },
    MalformedObservation { message: String },
    Timeout { message: String },
    Cancelled { message: String },
    StorageFailure { message: String },
    TransportFailure { message: String },
    UncertainExternalOutcome { message: String },
}

impl BoundaryError {
    pub fn capability(message: impl Into<String>) -> Self {
        Self::CapabilityUnavailable {
            message: message.into(),
        }
    }

    pub fn malformed(message: impl Into<String>) -> Self {
        Self::MalformedObservation {
            message: message.into(),
        }
    }

    pub fn storage(message: impl Into<String>) -> Self {
        Self::StorageFailure {
            message: message.into(),
        }
    }

    pub fn transport(message: impl Into<String>) -> Self {
        Self::TransportFailure {
            message: message.into(),
        }
    }

    pub fn uncertain(message: impl Into<String>) -> Self {
        Self::UncertainExternalOutcome {
            message: message.into(),
        }
    }

    pub fn class(&self) -> molten_node_host::error::FailureClass {
        match self {
            Self::CapabilityUnavailable { .. } => molten_node_host::error::FailureClass::CapabilityUnavailable,
            Self::MalformedObservation { .. } => molten_node_host::error::FailureClass::MalformedObservation,
            Self::Timeout { .. } => molten_node_host::error::FailureClass::Timeout,
            Self::Cancelled { .. } => molten_node_host::error::FailureClass::Cancelled,
            Self::StorageFailure { .. } => molten_node_host::error::FailureClass::StorageFailure,
            Self::TransportFailure { .. } => molten_node_host::error::FailureClass::TransportFailure,
            Self::UncertainExternalOutcome { .. } => molten_node_host::error::FailureClass::UncertainExternalOutcome,
        }
    }

    fn from_class(class: molten_node_host::error::FailureClass, message: String) -> Self {
        match class {
            molten_node_host::error::FailureClass::CapabilityUnavailable => Self::CapabilityUnavailable { message },
            molten_node_host::error::FailureClass::MalformedObservation => Self::MalformedObservation { message },
            molten_node_host::error::FailureClass::Timeout => Self::Timeout { message },
            molten_node_host::error::FailureClass::Cancelled => Self::Cancelled { message },
            molten_node_host::error::FailureClass::StorageFailure => Self::StorageFailure { message },
            molten_node_host::error::FailureClass::TransportFailure => Self::TransportFailure { message },
            molten_node_host::error::FailureClass::UncertainExternalOutcome => {
                Self::UncertainExternalOutcome { message }
            }
        }
    }

    pub fn contains(&self, pattern: &str) -> bool {
        self.message().contains(pattern)
    }

    pub fn message(&self) -> &str {
        match self {
            Self::CapabilityUnavailable { message }
            | Self::MalformedObservation { message }
            | Self::Timeout { message }
            | Self::Cancelled { message }
            | Self::StorageFailure { message }
            | Self::TransportFailure { message }
            | Self::UncertainExternalOutcome { message } => message,
        }
    }
}

impl std::fmt::Display for BoundaryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.class().as_str(), self.message())
    }
}

impl std::error::Error for BoundaryError {}

impl From<molten_node_host::error::Failure> for BoundaryError {
    fn from(error: molten_node_host::error::Failure) -> Self {
        match error {
            molten_node_host::error::Failure::Classified { class, message } => Self::from_class(class, message),
            other => Self::capability(other.to_string()),
        }
    }
}

// r[impl molten.modularity.fabric_boundary.errors]
impl From<BoundaryError> for molten_node_host::error::Failure {
    /// Keeps the port's class, including uncertainty, instead of flattening it into harness text.
    fn from(error: BoundaryError) -> Self {
        let class = error.class();
        match error {
            BoundaryError::CapabilityUnavailable { message }
            | BoundaryError::MalformedObservation { message }
            | BoundaryError::Timeout { message }
            | BoundaryError::Cancelled { message }
            | BoundaryError::StorageFailure { message }
            | BoundaryError::TransportFailure { message }
            | BoundaryError::UncertainExternalOutcome { message } => {
                molten_node_host::error::Failure::classified(class, message)
            }
        }
    }
}

pub type BoundaryResult<T> = std::result::Result<T, BoundaryError>;

#[cfg(test)]
mod tests {
    use super::*;

    // r[verify molten.modularity.fabric_boundary.adapters.transport_error]
    #[test]
    fn typed_failures_retain_infrastructure_ownership() {
        let storage = BoundaryError::storage("commit failed");
        let transport = BoundaryError::transport("peer disconnected after submission");
        let uncertain = BoundaryError::uncertain("effect may have happened");

        assert!(matches!(storage, BoundaryError::StorageFailure { .. }));
        assert!(matches!(transport, BoundaryError::TransportFailure { .. }));
        assert!(matches!(uncertain, BoundaryError::UncertainExternalOutcome { .. }));
        assert!(transport.to_string().contains("transport failure"));
    }

    #[test]
    fn malformed_observation_does_not_become_policy_denial() {
        let error = BoundaryError::malformed("clock moved backwards");
        let molten = molten_node_host::error::Failure::from(error.clone());

        assert!(matches!(error, BoundaryError::MalformedObservation { .. }));
        assert!(molten.to_string().contains("malformed observation"));
        assert!(!molten.to_string().contains("policy denied"));
    }

    // r[verify molten.modularity.fabric_boundary.errors]
    #[test]
    fn every_boundary_class_survives_conversion_both_ways() {
        for error in [
            BoundaryError::capability("capability"),
            BoundaryError::malformed("malformed"),
            BoundaryError::Timeout {
                message: "timeout".to_string(),
            },
            BoundaryError::Cancelled {
                message: "cancelled".to_string(),
            },
            BoundaryError::storage("storage"),
            BoundaryError::transport("transport"),
            BoundaryError::uncertain("uncertain"),
        ] {
            let failure = molten_node_host::error::Failure::from(error.clone());
            assert_eq!(failure.class(), Some(error.class()));
            assert!(!matches!(failure, molten_node_host::error::Failure::InvalidHarness(_)));
            assert_eq!(failure.to_string(), error.to_string());
            assert_eq!(BoundaryError::from(failure), error);
        }
    }

    #[test]
    fn unclassified_failures_stay_unclassified() {
        let failure = molten_node_host::error::Failure::invalid_harness("uncertain external outcome: looks classified");
        assert_eq!(failure.class(), None);
        assert!(matches!(BoundaryError::from(failure), BoundaryError::CapabilityUnavailable { .. }));
    }
}
