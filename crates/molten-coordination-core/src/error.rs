//! Typed reasons a coordination transition, clock sample, or token installation is refused.
//!
//! Every refusal depends only on its inputs. The `molten` shell converts each variant into the
//! `Failure` the pre-extraction code produced; the rendered text below is that failure's message.

use molten_preserves_core::identity::RefError;

pub type Result<T, E = CoordinationError> = core::result::Result<T, E>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoordinationError {
    /// The input breaks a coordination invariant; the text names it.
    Denied(&'static str),
    /// A required field is empty; `label` names it.
    EmptyField { label: &'static str },
    /// A field that must hold a canonical content ref does not; `label` names the field.
    ContentRef {
        label: &'static str,
        value: String,
        issue: RefError,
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
}

impl core::fmt::Display for CoordinationError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Denied(message) => formatter.write_str(message),
            Self::EmptyField { label } => write!(formatter, "{label} must not be empty"),
            Self::ContentRef { label, value, issue } => {
                write!(formatter, "{label} must be a canonical blake3 content ref: {issue}, got {value}")
            }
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
        }
    }
}

impl core::error::Error for CoordinationError {}
