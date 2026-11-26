//! The closed cause vocabulary of a committed turn.
//!
//! The cause comes from the transition input. It is never derived from a wall clock, and an
//! unknown or absent cause fails validation.

/// The release reason of a linked task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskReleaseReason {
    Cancelled,
    Normal,
}

impl TaskReleaseReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cancelled => "cancelled",
            Self::Normal => "normal",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "cancelled" => Some(Self::Cancelled),
            "normal" => Some(Self::Normal),
            _ => None,
        }
    }
}

/// Why a turn cause was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeCauseIssue {
    MalformedCause(String),
    UnknownCause(String),
    UnknownReleaseReason(String),
    DescriptionTooLong { actual: usize, maximum: usize },
}

/// The largest external cause description, in bytes.
pub const MAX_CAUSE_DESCRIPTION_BYTES: usize = 256;
