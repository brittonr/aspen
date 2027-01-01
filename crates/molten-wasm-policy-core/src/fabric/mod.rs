//! Pure `#![no_std]` policy kernel for the separately admitted `molten.wasm.component.fabric.v1`
//! (`aspen:fabric@1.0.0`) closed no-WASI Mantle world.
//!
//! Leaves `molten.wasm.component.v1` and contract-only `molten.wasm.component.effects.v1`
//! (`execution_admitted = false`) completely untouched.
// r[impl molten.wasm_component.admitted_fabric_effect_world]

pub mod budget;
pub mod capabilities;
pub mod operations;
pub mod profile;
pub mod session;

pub use self::operations::Interface;
pub use self::operations::Operation;

pub const PROFILE_SCHEMA: &str = "molten.wasm-component-fabric-profile.v1";
pub const PROFILE_SCHEMA_VERSION: u32 = 1;
pub const PROFILE_SOURCE_LANGUAGE: &str = "nickel";
pub const PROFILE_ID: &str = "molten.wasm.component.fabric.v1";
pub const WIT_PACKAGE: &str = "aspen:fabric@1.0.0";
pub const WIT_WORLD: &str = "fabric-component";
pub const WIT_SOURCE_REF: &str = "blake3:2dc4271c6c5c0b61bdd2cc1910cf9ad7ade1dc78494ac24f7785fdc0f08dcb0b";
pub const MAX_PRESERVES_DEPTH: u64 = 32;
pub const MAX_PRESERVES_NODES: u64 = 4_096;
pub const MAX_CONTAINER_ITEMS: u64 = 4_096;

pub const ALLOWED_IMPORTS: &[&str] = &[
    "aspen:fabric/actor@1.0.0",
    "aspen:fabric/blob@1.0.0",
    "aspen:fabric/dataspace@1.0.0",
    "aspen:fabric/state@1.0.0",
    "aspen:fabric/telemetry@1.0.0",
    "aspen:fabric/time@1.0.0",
];

pub const ALLOWED_EXPORTS: &[&str] = &["invoke"];

pub const REQUIRED_CURRENT_INPUTS: &[&str] = &[
    "policy",
    "basalt-ucan",
    "generation",
    "incarnation",
    "resources",
    "recorded-effect",
    "request-sequence",
    "host-future-deadline",
];

pub const NON_CLAIMS: &[&str] = &[
    "not-behavioral-correctness",
    "not-semantic-equivalence",
    "not-authority",
    "not-release-eligibility",
    "not-whole-system-safety",
    "not-build-trust-transfer",
    "not-hardware-side-channel-immunity",
    "not-multihost-production-qualification",
];

/// Closed denial taxonomy for `molten.wasm.component.fabric.v1` policy admission and execution.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum DenialClass {
    AmbientWasiDenied,
    UndeclaredImport,
    InvalidImportSurface,
    CapabilityNotGranted,
    GrantRevoked,
    ResourceScopeMismatch,
    InvalidEvidenceRef,
    InvalidBudget,
    FuelExhausted,
    MemoryBudgetExceeded,
    HostcallByteBudgetExceeded,
    HostcallCountExceeded,
    HostDeadlineExceeded,
    StaleFence,
    NonMonotoneSequence,
    SessionPoisoned,
    ReservationInFlight,
    ReservationMismatch,
    NonCanonicalPayload,
    InvalidProfile,
    ReplayEnvironmentUnsafe,
    ReplayDivergence,
}

impl DenialClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AmbientWasiDenied => "ambient-wasi-denied",
            Self::UndeclaredImport => "undeclared-import",
            Self::InvalidImportSurface => "invalid-import-surface",
            Self::CapabilityNotGranted => "capability-not-granted",
            Self::GrantRevoked => "grant-revoked",
            Self::ResourceScopeMismatch => "resource-scope-mismatch",
            Self::InvalidEvidenceRef => "invalid-evidence-ref",
            Self::InvalidBudget => "invalid-budget",
            Self::FuelExhausted => "fuel-exhausted",
            Self::MemoryBudgetExceeded => "memory-budget-exceeded",
            Self::HostcallByteBudgetExceeded => "hostcall-byte-budget-exceeded",
            Self::HostcallCountExceeded => "hostcall-count-exceeded",
            Self::HostDeadlineExceeded => "host-deadline-exceeded",
            Self::StaleFence => "stale-fence",
            Self::NonMonotoneSequence => "non-monotone-sequence",
            Self::SessionPoisoned => "session-poisoned",
            Self::ReservationInFlight => "reservation-in-flight",
            Self::ReservationMismatch => "reservation-mismatch",
            Self::NonCanonicalPayload => "non-canonical-payload",
            Self::InvalidProfile => "invalid-profile",
            Self::ReplayEnvironmentUnsafe => "replay-environment-unsafe",
            Self::ReplayDivergence => "replay-divergence",
        }
    }
}

/// Deterministic, classified denial returned by `fabric` pure policy checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Denial {
    pub class: DenialClass,
    pub detail: alloc::string::String,
}

impl Denial {
    pub fn new(class: DenialClass, detail: impl Into<alloc::string::String>) -> Self {
        Self {
            class,
            detail: detail.into(),
        }
    }
}

impl core::fmt::Display for Denial {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{}: {}", self.class.as_str(), self.detail)
    }
}

impl core::error::Error for Denial {}

pub type Result<T> = core::result::Result<T, Denial>;
