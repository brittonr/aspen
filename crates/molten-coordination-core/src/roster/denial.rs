//! Typed reasons the control registry refuses a value, command, read, or consensus input.
//!
//! `Display` is the message of the `Failure::InvalidHarness` the pre-extraction shell produced, so
//! the shell converts with `Failure::from_kernel` and keeps class and text.

use molten_preserves_core::fault::Classified;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type TryFromIntError = core::num::TryFromIntError;
type BoundError = molten_preserves_core::bounded::BoundError;
type FailureKind = molten_preserves_core::fault::FailureKind;
type RefError = molten_preserves_core::identity::RefError;

pub type Result<T, E = RegistryError> = core::result::Result<T, E>;

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RegistryError {
    /// A collection or count bound.
    Bound(BoundError),
    /// A fixed denial; the text names it.
    Denied(&'static str),
    /// `expected <{label} ...>`: the value is not that record with the expected arity.
    RecordShape { label: &'static str },
    /// `expected string for {field}`.
    ExpectedString { field: &'static str },
    /// `expected sequence for {field}`.
    ExpectedSequence { field: &'static str },
    /// `expected u64 for {field}`.
    ExpectedU64 { field: &'static str },
    /// `u64 out of range for {field}: {issue}`.
    U64OutOfRange {
        field: &'static str,
        issue: crate::packed::IntegerOutOfRange,
    },
    /// `expected bool for {field}`.
    ExpectedBool { field: &'static str },
    /// A field that must hold a canonical content ref does not.
    ContentRef {
        label: &'static str,
        value: String,
        issue: RefError,
    },
    /// `{label} must not be empty`.
    EmptyField { label: &'static str },
    /// `{label} list must not be empty`.
    EmptyList { label: &'static str },
    /// A record carries another schema id than the one expected.
    SchemaMismatch {
        field: &'static str,
        expected: &'static str,
        actual: String,
    },
    /// `{context} missing passing {name} check`.
    MissingCheck { context: &'static str, name: &'static str },
    /// `unsupported {subject} {value}`.
    Unsupported { subject: &'static str, value: String },
    /// A control-registry operation outside the namespaces that admit it.
    OperationNotAdmitted { operation: String, namespace: String },
    /// A group id without the `raft:` prefix.
    GroupIdPrefix { group_id: String },
    /// A group manifest naming another state machine than the control registry.
    UnsupportedStateMachine { state_machine: String },
    /// The engine registry does not admit the manifest's profile for the requested environment.
    ProfileNotAdmitted {
        profile: String,
        environment: String,
        status: String,
        diagnostics: String,
    },
    /// Two engine registry entries share a profile and version.
    DuplicateEngineEntry { key: String },
    /// An engine asked for a capability it does not support.
    UnsupportedCapability { engine: String, capability: String },
    /// A fixture sequence number does not fit `u64`.
    FixtureSequence(TryFromIntError),
}

impl From<BoundError> for RegistryError {
    fn from(error: BoundError) -> Self {
        Self::Bound(error)
    }
}

impl core::fmt::Display for RegistryError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Bound(error) => core::fmt::Display::fmt(error, formatter),
            Self::Denied(message) => formatter.write_str(message),
            Self::RecordShape { label } => write!(formatter, "expected <{label} ...>"),
            Self::ExpectedString { field } => write!(formatter, "expected string for {field}"),
            Self::ExpectedSequence { field } => write!(formatter, "expected sequence for {field}"),
            Self::ExpectedU64 { field } => write!(formatter, "expected u64 for {field}"),
            Self::U64OutOfRange { field, issue } => write!(formatter, "u64 out of range for {field}: {issue}"),
            Self::ExpectedBool { field } => write!(formatter, "expected bool for {field}"),
            Self::ContentRef { label, value, issue } => write!(
                formatter,
                "expected canonical content ref for {label}, got {value}: {}{issue}, got {value}",
                molten_preserves_core::view::NESTED_INVALID_HARNESS_PREFIX
            ),
            Self::EmptyField { label } => write!(formatter, "{label} must not be empty"),
            Self::EmptyList { label } => write!(formatter, "{label} list must not be empty"),
            Self::SchemaMismatch {
                field,
                expected,
                actual,
            } => write!(formatter, "expected {field} {expected}, got {actual}"),
            Self::MissingCheck { context, name } => write!(formatter, "{context} missing passing {name} check"),
            Self::Unsupported { subject, value } => write!(formatter, "unsupported {subject} {value}"),
            Self::OperationNotAdmitted { operation, namespace } => {
                write!(formatter, "operation {operation} is not admitted for namespace {namespace}")
            }
            Self::GroupIdPrefix { group_id } => {
                write!(formatter, "raft group id must start with raft:, got {group_id}")
            }
            Self::UnsupportedStateMachine { state_machine } => write!(
                formatter,
                "unsupported raft state machine {state_machine}; expected {}",
                super::CONTROL_REGISTRY_STATE_MACHINE
            ),
            Self::ProfileNotAdmitted {
                profile,
                environment,
                status,
                diagnostics,
            } => write!(
                formatter,
                "consensus profile {profile} is not admitted for {environment} runtime; status {status}; diagnostics {diagnostics}"
            ),
            Self::DuplicateEngineEntry { key } => {
                write!(formatter, "duplicate consensus engine registry entry {key}")
            }
            Self::UnsupportedCapability { engine, capability } => {
                write!(formatter, "consensus engine {engine} does not support capability {capability}")
            }
            Self::FixtureSequence(error) => write!(formatter, "fixture sequence overflow: {error}"),
        }
    }
}

impl core::error::Error for RegistryError {}

impl Classified for RegistryError {
    fn failure_kind(&self) -> FailureKind {
        FailureKind::InvalidHarness
    }
}
