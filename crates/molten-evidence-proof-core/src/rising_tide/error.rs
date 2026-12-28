//! Typed errors returned by Rising-Tide validation, signing, verification, and scheduling.

use super::ScheduleSkipReason;

/// Typed errors returned by Rising-Tide validation, signing, verification, and scheduling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RisingTideError {
    InvalidSchema {
        expected: &'static str,
        actual: alloc::string::String,
    },
    EmptyField(&'static str),
    EmptyNonClaims,
    BlankNonClaim {
        index: usize,
    },
    InvalidHexDigest {
        field: &'static str,
        detail: &'static str,
    },
    InvalidSignerKeyId(alloc::string::String),
    InvalidSignature(alloc::string::String),
    EmptyTrustedKeyset,
    UntrustedSigner(alloc::string::String),
    InvalidBreakGlass(alloc::string::String),
    InvalidSchedule(alloc::string::String),
    ScheduleNotEligible {
        schedule_id: alloc::string::String,
        reason: ScheduleSkipReason,
    },
    ScheduleNotDue {
        schedule_id: alloc::string::String,
        next_due_unix_secs: u64,
        now_unix_secs: u64,
    },
    GenerationFenceOverflow {
        schedule_id: alloc::string::String,
    },
    ParseError(alloc::string::String),
}

impl core::fmt::Display for RisingTideError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidSchema { expected, actual } => {
                write!(formatter, "invalid schema: expected {expected}, got {actual}")
            }
            Self::EmptyField(field) => write!(formatter, "required field `{field}` must not be empty"),
            Self::EmptyNonClaims => formatter.write_str("`non_claims` must contain at least one explicit non-claim"),
            Self::BlankNonClaim { index } => {
                write!(formatter, "`non_claims[{index}]` must not be empty or whitespace")
            }
            Self::InvalidHexDigest { field, detail } => {
                write!(formatter, "invalid hex digest for `{field}`: {detail}")
            }
            Self::InvalidSignerKeyId(detail) => write!(formatter, "invalid signer_key_id: {detail}"),
            Self::InvalidSignature(detail) => write!(formatter, "invalid Ed25519 signature: {detail}"),
            Self::EmptyTrustedKeyset => formatter.write_str(
                "trusted_pubkeys must be non-empty (fail-closed: self-signed unpinned signers are rejected)",
            ),
            Self::UntrustedSigner(key_id) => write!(formatter, "signer_key_id `{key_id}` is not in trusted keys"),
            Self::InvalidBreakGlass(detail) => write!(formatter, "invalid hardware break-glass override: {detail}"),
            Self::InvalidSchedule(detail) => write!(formatter, "invalid schedule: {detail}"),
            Self::ScheduleNotEligible { schedule_id, reason } => {
                write!(formatter, "schedule `{schedule_id}` is not eligible on host: {reason:?}")
            }
            Self::ScheduleNotDue {
                schedule_id,
                next_due_unix_secs,
                now_unix_secs,
            } => write!(
                formatter,
                "schedule `{schedule_id}` is not due yet (next_due={next_due_unix_secs}, now={now_unix_secs})"
            ),
            Self::GenerationFenceOverflow { schedule_id } => {
                write!(formatter, "schedule `{schedule_id}` generation_fence overflow")
            }
            Self::ParseError(detail) => write!(formatter, "parse error: {detail}"),
        }
    }
}

impl core::error::Error for RisingTideError {}
