//! Shape refusals while reading canonical resource records.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum DecodeError {
    /// `expected <{label} ...>`: the value is not a `label` record of the expected arity.
    RecordShape { label: &'static str },
    /// A resource grant whose validity field is not `<validity not-before expires-at>`.
    MissingValidity,
    /// Neither `<none>` nor `<some "blake3:...">`.
    OptionalRefShape { label: &'static str },
    /// Neither `<none>` nor `<some n>`.
    OptionalU64Shape,
    /// `expected sequence for {label}`.
    ExpectedSequence { label: &'static str },
    /// A checks entry that is not `<check name status>`.
    CheckShape,
    /// A resource record without the passing check its law requires.
    MissingPassingCheck { name: &'static str },
    /// `expected {field} {expected}, got {actual}`: a schema id other than the record's own.
    SchemaMismatch {
        field: &'static str,
        expected: &'static str,
        actual: String,
    },
    /// `expected string for {field}`.
    ExpectedString { field: &'static str },
    /// `expected u64 for {field}`: the value is not an integer.
    ExpectedU64 { field: &'static str },
    /// An integer outside `u64`; `value` is its decimal text.
    U64OutOfRange { field: &'static str, value: String },
}

impl core::fmt::Display for DecodeError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::RecordShape { label } => write!(formatter, "expected <{label} ...>"),
            Self::MissingValidity => formatter.write_str("resource grant missing validity"),
            Self::OptionalRefShape { label } => write!(formatter, "expected optional ref for {label}"),
            Self::OptionalU64Shape => formatter.write_str("expected optional u64"),
            Self::ExpectedSequence { label } => write!(formatter, "expected sequence for {label}"),
            Self::CheckShape => formatter.write_str("expected resource check"),
            Self::MissingPassingCheck { name } => {
                write!(formatter, "resource evidence missing passing {name} check")
            }
            Self::SchemaMismatch {
                field,
                expected,
                actual,
            } => {
                write!(formatter, "expected {field} {expected}, got {actual}")
            }
            Self::ExpectedString { field } => write!(formatter, "expected string for {field}"),
            Self::ExpectedU64 { field } => write!(formatter, "expected u64 for {field}"),
            Self::U64OutOfRange { field, value } => {
                write!(formatter, "u64 out of range for {field}: The value {value} is out of range")
            }
        }
    }
}
