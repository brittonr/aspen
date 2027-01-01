#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WallClockObservation {
    pub profile_ref: String,
    pub unix_nanos: u64,
    pub uncertainty_nanos: u64,
    pub observation_sequence: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonotonicInstant {
    pub profile_ref: String,
    pub ticks: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalEventTime {
    pub profile_ref: String,
    pub position: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualInstant {
    pub profile_ref: String,
    pub ticks: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedDuration {
    pub profile_ref: String,
    pub domain: super::super::TimeDomain,
    pub ticks: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TimeValue {
    Wall(WallClockObservation),
    Monotonic(MonotonicInstant),
    Logical(LogicalEventTime),
    Virtual(VirtualInstant),
}

impl TimeValue {
    pub const fn domain(&self) -> super::super::TimeDomain {
        match self {
            Self::Wall(_) => super::super::TimeDomain::WallClock,
            Self::Monotonic(_) => super::super::TimeDomain::Monotonic,
            Self::Logical(_) => super::super::TimeDomain::Logical,
            Self::Virtual(_) => super::super::TimeDomain::Virtual,
        }
    }

    pub fn profile_ref(&self) -> &str {
        match self {
            Self::Wall(value) => &value.profile_ref,
            Self::Monotonic(value) => &value.profile_ref,
            Self::Logical(value) => &value.profile_ref,
            Self::Virtual(value) => &value.profile_ref,
        }
    }

    pub const fn ticks(&self) -> u64 {
        match self {
            Self::Wall(value) => value.unix_nanos,
            Self::Monotonic(value) => value.ticks,
            Self::Logical(value) => value.position,
            Self::Virtual(value) => value.ticks,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeArithmeticError {
    ProfileMismatch {
        expected: String,
        actual: String,
    },
    DomainMismatch {
        expected: super::super::TimeDomain,
        actual: super::super::TimeDomain,
    },
    UnsupportedDomain(super::super::TimeDomain),
    DurationLimitExceeded {
        actual: u64,
        maximum: u64,
    },
    UncertaintyLimitExceeded {
        actual: u64,
        maximum: u64,
    },
    Overflow,
    Underflow,
    NonIncreasingSequence,
    MalformedConversionEvidence(String),
    ConversionSourceMismatch,
    ConversionTargetMismatch,
}
