//! Refusals of well-formed inputs that break a resource law.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Denial {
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

impl core::fmt::Display for Denial {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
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
