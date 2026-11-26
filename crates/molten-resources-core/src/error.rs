//! Typed reasons a resource input is refused.
//!
//! Every refusal is deterministic: it depends only on the inputs. All of them are invalid-input
//! refusals; the `molten` shell keeps that class and the exact text when it converts one into its
//! `Failure` at the module boundary.

use molten_preserves_core::identity::RefError;

pub type Result<T, E = ResourceError> = core::result::Result<T, E>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceError {
    /// `field` must hold a canonical `blake3:` content ref and `reference` does not.
    ContentRef {
        field: &'static str,
        reference: String,
        issue: RefError,
    },
    /// A required text field is empty or whitespace.
    Empty { field: &'static str },
    /// A bounded collection holds more items than its admitted maximum.
    CountExceeds {
        subject: &'static str,
        count: usize,
        maximum: usize,
    },
    /// A text field exceeds its byte bound; `value` is echoed only for identifiers.
    TooLong {
        subject: &'static str,
        maximum: usize,
        value: Option<String>,
    },
    /// An identifier uses characters outside its admitted alphabet.
    InvalidCharacters { subject: &'static str, value: String },
    /// A resource generation is zero; generations start at one.
    ZeroGeneration,
    /// A status condition claims a generation the resource has not reached.
    ObservedGenerationAhead { observed: u64, current: u64 },
    /// A status condition carries no evidence ref.
    MissingConditionEvidence,
    /// A deletion-gate fact exceeds the per-fact byte bound.
    DeletionFactTooLarge { maximum: usize },
    /// The watch event at `index` names generation zero.
    WatchEventZeroGeneration { index: usize },
    /// The watch event at `index` does not advance its cursor.
    NonAdvancingCursor { index: usize, prior: u64, next: u64 },
    /// Consecutive watch events leave a gap: `previous_next` should equal `prior`.
    CursorGap { previous_next: u64, next: u64, prior: u64 },
    /// A resume cursor precedes the retained watch window, so the observer must relist.
    StaleCursor { resume: u64, window_start: u64 },
    /// A cross-scope selector arrived without cross-scope observer authority.
    CrossScopeSelector,
    /// A label selector key is outside the observer's label authority.
    UnauthorizedLabelSelector { key: String },
    /// A placement request asks for more of `resource` than its own limit.
    RequestExceedsLimit { resource: &'static str },
}

impl core::fmt::Display for ResourceError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::ContentRef {
                field,
                reference,
                issue,
            } => {
                write!(formatter, "expected canonical content ref for {field}, got {reference}: {issue}")
            }
            Self::Empty { field } => write!(formatter, "{field} must not be empty"),
            Self::CountExceeds {
                subject,
                count,
                maximum,
            } => {
                write!(formatter, "{subject} count {count} exceeds maximum {maximum}")
            }
            Self::TooLong {
                subject,
                maximum,
                value: Some(value),
            } => {
                write!(formatter, "{subject} exceeds maximum length {maximum}: {value}")
            }
            Self::TooLong {
                subject,
                maximum,
                value: None,
            } => {
                write!(formatter, "{subject} exceeds maximum length {maximum}")
            }
            Self::InvalidCharacters { subject, value } => {
                write!(formatter, "{subject} contains invalid characters: {value}")
            }
            Self::ZeroGeneration => formatter.write_str("resource generation must be at least 1"),
            Self::ObservedGenerationAhead { observed, current } => {
                write!(formatter, "observed generation {observed} exceeds current generation {current}")
            }
            Self::MissingConditionEvidence => {
                formatter.write_str("status condition must have at least one evidence ref")
            }
            Self::DeletionFactTooLarge { maximum } => {
                write!(formatter, "deletion gate fact exceeds maximum {maximum} bytes")
            }
            Self::WatchEventZeroGeneration { index } => write!(formatter, "watch event {index} has zero generation"),
            Self::NonAdvancingCursor { index, prior, next } => {
                write!(formatter, "watch event {index} has non-advancing cursor: {prior} -> {next}")
            }
            Self::CursorGap {
                previous_next,
                next,
                prior,
            } => write!(
                formatter,
                "cursor gap between event {previous_next} -> {next}: expected prior {previous_next} but got {prior}"
            ),
            Self::StaleCursor { resume, window_start } => {
                write!(formatter, "stale cursor {resume} before retained window start {window_start}, must relist")
            }
            Self::CrossScopeSelector => {
                formatter.write_str("cross-scope selector denied: missing cross-scope authority")
            }
            Self::UnauthorizedLabelSelector { key } => write!(formatter, "unauthorized label selector: {key}"),
            Self::RequestExceedsLimit { resource } => write!(formatter, "{resource} request exceeds limit"),
        }
    }
}

impl core::error::Error for ResourceError {}
