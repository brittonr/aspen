//! Closed host error taxonomy, execution fence, and guest SDK error types matching
//! `wit/aspen-fabric/fabric.wit`.
// r[impl molten.wasm_component.official_aspen_sdk]

/// Closed host error classification mirroring `aspen:fabric/types@1.0.0#host-error-class`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum HostErrorClass {
    PermissionDenied,
    BudgetExceeded,
    StaleFence,
    NonMonotoneSequence,
    SessionPoisoned,
    InvalidPayload,
    DeadlineExceeded,
    UncertainOutcome,
    HostFault,
}

impl HostErrorClass {
    pub const ALL: [Self; 9] = [
        Self::PermissionDenied,
        Self::BudgetExceeded,
        Self::StaleFence,
        Self::NonMonotoneSequence,
        Self::SessionPoisoned,
        Self::InvalidPayload,
        Self::DeadlineExceeded,
        Self::UncertainOutcome,
        Self::HostFault,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PermissionDenied => "permission-denied",
            Self::BudgetExceeded => "budget-exceeded",
            Self::StaleFence => "stale-fence",
            Self::NonMonotoneSequence => "non-monotone-sequence",
            Self::SessionPoisoned => "session-poisoned",
            Self::InvalidPayload => "invalid-payload",
            Self::DeadlineExceeded => "deadline-exceeded",
            Self::UncertainOutcome => "uncertain-outcome",
            Self::HostFault => "host-fault",
        }
    }

    #[must_use]
    pub fn parse_str(value: &str) -> Option<Self> {
        match value {
            "permission-denied" => Some(Self::PermissionDenied),
            "budget-exceeded" => Some(Self::BudgetExceeded),
            "stale-fence" => Some(Self::StaleFence),
            "non-monotone-sequence" => Some(Self::NonMonotoneSequence),
            "session-poisoned" => Some(Self::SessionPoisoned),
            "invalid-payload" => Some(Self::InvalidPayload),
            "deadline-exceeded" => Some(Self::DeadlineExceeded),
            "uncertain-outcome" => Some(Self::UncertainOutcome),
            "host-fault" => Some(Self::HostFault),
            _ => None,
        }
    }
}

impl core::fmt::Display for HostErrorClass {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Explicit host error carrier mirroring `aspen:fabric/types@1.0.0#host-error`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostError {
    pub class: HostErrorClass,
    pub code: alloc::string::String,
    pub detail: alloc::string::String,
}

impl HostError {
    pub fn new(
        class: HostErrorClass,
        code: impl Into<alloc::string::String>,
        detail: impl Into<alloc::string::String>,
    ) -> Self {
        Self {
            class,
            code: code.into(),
            detail: detail.into(),
        }
    }
}

impl core::fmt::Display for HostError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{} [{}]: {}", self.class, self.code, self.detail)
    }
}

impl core::error::Error for HostError {}

/// Active lifecycle fence and monotone sequence mirroring
/// `aspen:fabric/types@1.0.0#execution-fence`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExecutionFence {
    pub generation: u64,
    pub incarnation: u64,
    pub sequence: u64,
}

/// Unified typed error returned by `aspen-sdk` capability handles and guest handlers.
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ClientError {
    Host(HostError),
    Codec(crate::wire::CodecError),
    InvalidContentRef(molten_preserves_core::identity::RefError),
    Handler(alloc::string::String),
}

impl ClientError {
    pub fn handler(detail: impl Into<alloc::string::String>) -> Self {
        Self::Handler(detail.into())
    }
}

impl From<HostError> for ClientError {
    fn from(error: HostError) -> Self {
        Self::Host(error)
    }
}

impl From<crate::wire::CodecError> for ClientError {
    fn from(error: crate::wire::CodecError) -> Self {
        Self::Codec(error)
    }
}

impl From<molten_preserves_core::identity::RefError> for ClientError {
    fn from(error: molten_preserves_core::identity::RefError) -> Self {
        Self::InvalidContentRef(error)
    }
}

impl core::fmt::Display for ClientError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Host(error) => write!(formatter, "fabric host error: {error}"),
            Self::Codec(error) => write!(formatter, "preserves codec error: {error}"),
            Self::InvalidContentRef(error) => write!(formatter, "invalid content ref: {error}"),
            Self::Handler(detail) => write!(formatter, "handler error: {detail}"),
        }
    }
}

impl core::error::Error for ClientError {}
