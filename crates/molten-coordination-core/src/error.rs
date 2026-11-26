//! Typed reasons a coordination transition, value, clock sample, or token installation is refused.
//!
//! Every refusal depends only on its inputs. `Display` is the message of the `Failure` the
//! pre-extraction shell produced, and [`Classified`] names its class, so the shell converts with
//! `Failure::from_kernel` and keeps both.

use molten_preserves_core::fault::Classified;

pub type Result<T, E = CoordinationError> = core::result::Result<T, E>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoordinationError {
    /// The input breaks a coordination invariant; the text names it.
    Denied(&'static str),
    /// The input breaks a coordination invariant; the rendered text names it and the offending
    /// values.
    Invalid(String),
    /// A required field is empty; `label` names it.
    EmptyField { label: String },
    /// A field that must hold a canonical content ref does not; `label` names the field.
    ContentRef {
        label: String,
        value: String,
        issue: molten_preserves_core::identity::RefError,
    },
    /// A clock sample comes from a basis other than the committed one.
    TimeBasisMismatch {
        sample_basis_ref: String,
        committed_basis_ref: String,
    },
    /// A clock sample regresses below the committed time.
    TimeRegression { sample_ticks: u64, committed_ticks: u64 },
    /// The retiring clock's reading in a basis transition regresses below the committed time.
    RetiringReadingRegression { reading_ticks: u64, committed_ticks: u64 },
    /// Coordination time passed the last tick at which a maximal lease stays representable.
    TimeExhausted { ticks: u64 },
    /// A requested lease is zero or longer than the largest admitted lease.
    LeaseTtl { ttl: u64 },
    /// A token claim names a service that issues no fencing token.
    NoFencingToken { service: String },
    /// Installing a token claim would displace the current holder.
    DisplacedHolder { service: String, key: String },
    /// A collection or count bound.
    Bound(molten_preserves_core::bounded::BoundError),
    /// The control registry refused a command, read, or value.
    Registry(crate::registry::RegistryError),
}

impl CoordinationError {
    /// The rendered text of the shell `Failure` this error converts into, as a diagnostic carries
    /// it.
    pub fn failure_text(&self) -> String {
        let prefix = molten_preserves_core::view::NESTED_INVALID_HARNESS_PREFIX;
        match self.failure_kind() {
            molten_preserves_core::fault::FailureKind::InvalidHarness => format!("{prefix}{self}"),
            molten_preserves_core::fault::FailureKind::Preserves => format!("preserves error: {self}"),
        }
    }
}

impl core::fmt::Display for CoordinationError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Denied(message) => formatter.write_str(message),
            Self::Invalid(message) => formatter.write_str(message),
            Self::EmptyField { label } => write!(formatter, "{label} must not be empty"),
            Self::ContentRef { label, value, issue } => write!(
                formatter,
                "{label} must be a canonical blake3 content ref: {}{issue}, got {value}",
                molten_preserves_core::view::NESTED_INVALID_HARNESS_PREFIX
            ),
            Self::Bound(error) => core::fmt::Display::fmt(error, formatter),
            Self::Registry(error) => core::fmt::Display::fmt(error, formatter),
            other => other.fmt_time_or_token(formatter),
        }
    }
}

impl CoordinationError {
    fn fmt_time_or_token(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TimeBasisMismatch {
                sample_basis_ref,
                committed_basis_ref,
            } => write!(
                formatter,
                "coordination clock basis {sample_basis_ref} does not match committed time basis {committed_basis_ref}"
            ),
            Self::TimeRegression {
                sample_ticks,
                committed_ticks,
            } => write!(
                formatter,
                "coordination clock sample {sample_ticks} regresses below committed time {committed_ticks}"
            ),
            Self::RetiringReadingRegression {
                reading_ticks,
                committed_ticks,
            } => write!(
                formatter,
                "coordination retiring clock reading {reading_ticks} regresses below committed time {committed_ticks}"
            ),
            Self::TimeExhausted { ticks } => {
                write!(
                    formatter,
                    "coordination time exhausted at {ticks}; no lease granted there would be representable"
                )
            }
            Self::LeaseTtl { ttl } => write!(
                formatter,
                "coordination lease ttl {ttl} must be within 1..={} clock ticks",
                crate::vocab::MAX_COORDINATION_LEASE_TICKS
            ),
            Self::NoFencingToken { service } => {
                write!(formatter, "coordination service {service} issues no fencing token")
            }
            Self::DisplacedHolder { service, key } => {
                write!(formatter, "coordination {service} token claim for {key} would displace a current holder")
            }
            _ => Ok(()),
        }
    }
}

impl core::error::Error for CoordinationError {}

impl Classified for CoordinationError {
    fn failure_kind(&self) -> molten_preserves_core::fault::FailureKind {
        match self {
            Self::Bound(error) => error.failure_kind(),
            Self::Registry(error) => error.failure_kind(),
            _ => molten_preserves_core::fault::FailureKind::InvalidHarness,
        }
    }
}

impl From<molten_preserves_core::bounded::BoundError> for CoordinationError {
    fn from(error: molten_preserves_core::bounded::BoundError) -> Self {
        Self::Bound(error)
    }
}

impl From<crate::registry::RegistryError> for CoordinationError {
    fn from(error: crate::registry::RegistryError) -> Self {
        Self::Registry(error)
    }
}

/// Builds an [`CoordinationError::Invalid`] from `format!` arguments.
macro_rules! invalid {
    ($($argument:tt)*) => {
        $crate::error::CoordinationError::Invalid(alloc::format!($($argument)*))
    };
}

pub(crate) use invalid;
