//! Issue taxonomy and stream-direction vocabulary for `molten-iroh-mesh-pool-v2`.

// r[impl molten.fabric_transport.pooled_multiplexed_mesh]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum MeshStreamKind {
    BidirectionalRequest,
    UnidirectionalHeartbeat,
}

impl MeshStreamKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BidirectionalRequest => "bidirectional-request",
            Self::UnidirectionalHeartbeat => "unidirectional-heartbeat",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum MeshPoolIssue {
    ZeroBound(&'static str),
    BoundExceeded {
        field: &'static str,
        actual: u64,
        maximum: u64,
    },
    InvalidIdentifier(&'static str),
    InvalidDigest,
    InvalidProfile,
    MixedProfileRejected,
    EarlyDataDenied,
    MissingServiceAuthority,
    StaleGeneration {
        active: u64,
        observed: u64,
    },
    GenerationDidNotAdvance {
        active: u64,
        proposed: u64,
    },
    PoolCapacityExhausted,
    ConnectionDraining,
    UnknownConnection,
    StreamBudgetExhausted(MeshStreamKind),
    StreamCountUnderflow(MeshStreamKind),
    InflightTrackerCapacityExhausted,
    DuplicatePendingStream,
    UnknownPendingStream,
    TimeoutWindowInvalid,
    CounterOverflow,
}

impl MeshPoolIssue {
    pub const fn code(self) -> &'static str {
        match self {
            Self::ZeroBound(_) => "mesh-pool-zero-bound",
            Self::BoundExceeded { .. } => "mesh-pool-bound-exceeded",
            Self::InvalidIdentifier(_) => "mesh-pool-invalid-identifier",
            Self::InvalidDigest => "mesh-pool-invalid-digest",
            Self::InvalidProfile => "mesh-pool-invalid-profile",
            Self::MixedProfileRejected => "mesh-pool-mixed-profile-rejected",
            Self::EarlyDataDenied => "mesh-pool-early-data-denied",
            Self::MissingServiceAuthority => "mesh-pool-missing-service-authority",
            Self::StaleGeneration { .. } => "mesh-pool-stale-generation",
            Self::GenerationDidNotAdvance { .. } => "mesh-pool-generation-did-not-advance",
            Self::PoolCapacityExhausted => "mesh-pool-capacity-exhausted",
            Self::ConnectionDraining => "mesh-pool-connection-draining",
            Self::UnknownConnection => "mesh-pool-unknown-connection",
            Self::StreamBudgetExhausted(_) => "mesh-pool-stream-budget-exhausted",
            Self::StreamCountUnderflow(_) => "mesh-pool-stream-count-underflow",
            Self::InflightTrackerCapacityExhausted => "mesh-pool-inflight-tracker-exhausted",
            Self::DuplicatePendingStream => "mesh-pool-duplicate-pending-stream",
            Self::UnknownPendingStream => "mesh-pool-unknown-pending-stream",
            Self::TimeoutWindowInvalid => "mesh-pool-timeout-window-invalid",
            Self::CounterOverflow => "mesh-pool-counter-overflow",
        }
    }
}
