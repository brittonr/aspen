//! Field-level refusals: empty, oversized, or malformed text and non-canonical content refs.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type RefError = molten_preserves_core::identity::RefError;

const NESTED_INVALID_HARNESS_PREFIX: &str = molten_preserves_core::view::NESTED_INVALID_HARNESS_PREFIX;

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum FieldError {
    /// `field` must hold a canonical `blake3:` content ref and `reference` does not. The text
    /// nests the ref-validation failure, as the shell's message did.
    ContentRef {
        field: &'static str,
        reference: String,
        issue: RefError,
    },
    /// A content ref checked without a field name: `{issue}, got {reference}`.
    BareContentRef { reference: String, issue: RefError },
    /// A required text field is empty or whitespace.
    Empty { field: &'static str },
    /// A text field exceeds its byte bound; `value` is echoed only for identifiers.
    TooLong {
        subject: &'static str,
        maximum: usize,
        value: Option<String>,
    },
    /// An identifier uses characters outside its admitted alphabet.
    InvalidCharacters { subject: &'static str, value: String },
    /// A runtime-limit token is empty.
    EmptyToken { field: &'static str },
    /// A runtime-limit token is not a lowercase ASCII token.
    InvalidToken { field: &'static str },
    /// A resource kind outside the admitted kind table.
    UnsupportedKind { kind: String },
}

impl core::fmt::Display for FieldError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ContentRef {
                field,
                reference,
                issue,
            } => write!(
                formatter,
                "expected canonical content ref for {field}, got {reference}: \
                 {NESTED_INVALID_HARNESS_PREFIX}{issue}, got {reference}"
            ),
            Self::BareContentRef { reference, issue } => write!(formatter, "{issue}, got {reference}"),
            Self::Empty { field } => write!(formatter, "{field} must not be empty"),
            Self::TooLong {
                subject,
                maximum,
                value: Some(value),
            } => write!(formatter, "{subject} exceeds maximum length {maximum}: {value}"),
            Self::TooLong {
                subject,
                maximum,
                value: None,
            } => write!(formatter, "{subject} exceeds maximum length {maximum}"),
            Self::InvalidCharacters { subject, value } => {
                write!(formatter, "{subject} contains invalid characters: {value}")
            }
            Self::EmptyToken { field } => write!(formatter, "{field} cannot be empty"),
            Self::InvalidToken { field } => write!(formatter, "{field} must be lowercase ascii token"),
            Self::UnsupportedKind { kind } => write!(formatter, "unsupported resource kind {kind}"),
        }
    }
}
