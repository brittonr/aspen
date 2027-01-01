//! Resource-local count and limit refusals. Collection bounds rendered `exceeds maximum` use the
//! shared `BoundError` instead.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CountError {
    /// `{label} count {count} exceeds bound {maximum}`: the grant and backpressure bounds.
    ExceedsBound {
        label: &'static str,
        count: u64,
        maximum: u64,
    },
    /// `{label} count overflow`: the next count does not fit.
    Overflow { label: &'static str },
    /// `{label} count exceeds {target} bound`: a count does not fit the `target` integer type.
    Conversion { label: &'static str, target: &'static str },
    /// A runtime limit or hard cap selected as zero.
    NonPositiveLimit { label: &'static str },
}

impl core::fmt::Display for CountError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ExceedsBound { label, count, maximum } => {
                write!(formatter, "{label} count {count} exceeds bound {maximum}")
            }
            Self::Overflow { label } => write!(formatter, "{label} count overflow"),
            Self::Conversion { label, target } => write!(formatter, "{label} count exceeds {target} bound"),
            Self::NonPositiveLimit { label } => write!(formatter, "{label} must be positive"),
        }
    }
}
