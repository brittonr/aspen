//! Record-reader denials of the authority, token, and effect parsers, rendered as the shell did.

/// Why an authority, capability-token, or effect record reader denied a value.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RecordError {
    /// `expected <{label} ...>`.
    RecordExpected { label: String },
    /// `expected u64 for {field}`.
    ExpectedU64 { field: String },
    /// `u64 out of range for {field}: The value {decimal} is out of range`.
    U64OutOfRange { field: String, decimal: String },
    /// `expected boolean for {field}`.
    ExpectedBoolean { field: &'static str },
    /// `expected {field} {expected}, got {actual}`: an authority schema mismatch.
    SchemaMismatch {
        field: &'static str,
        expected: &'static str,
        actual: String,
    },
    /// `unsupported {field} {actual}; expected {expected}`: a token or effect schema mismatch.
    UnsupportedSchema {
        field: &'static str,
        expected: &'static str,
        actual: String,
    },
    /// `authority evidence missing passing {check} check`.
    MissingPassingCheck { check: &'static str },
    /// `{holder} missing {check} check`.
    MissingCheck { holder: &'static str, check: &'static str },
    /// `effect check {name} status is {status}`.
    CheckNotPassing { name: String, status: String },
    /// `passing UCAN verification receipt has failing check {name}`.
    PassingReceiptFailingCheck { name: String },
}

impl core::fmt::Display for RecordError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::RecordExpected { label } => write!(formatter, "expected <{label} ...>"),
            Self::ExpectedU64 { field } => write!(formatter, "expected u64 for {field}"),
            Self::U64OutOfRange { field, decimal } => {
                write!(formatter, "u64 out of range for {field}: The value {decimal} is out of range")
            }
            Self::ExpectedBoolean { field } => write!(formatter, "expected boolean for {field}"),
            Self::SchemaMismatch {
                field,
                expected,
                actual,
            } => {
                write!(formatter, "expected {field} {expected}, got {actual}")
            }
            Self::UnsupportedSchema {
                field,
                expected,
                actual,
            } => {
                write!(formatter, "unsupported {field} {actual}; expected {expected}")
            }
            Self::MissingPassingCheck { check } => {
                write!(formatter, "authority evidence missing passing {check} check")
            }
            Self::MissingCheck { holder, check } => write!(formatter, "{holder} missing {check} check"),
            Self::CheckNotPassing { name, status } => write!(formatter, "effect check {name} status is {status}"),
            Self::PassingReceiptFailingCheck { name } => {
                write!(formatter, "passing UCAN verification receipt has failing check {name}")
            }
        }
    }
}

impl core::error::Error for RecordError {}
