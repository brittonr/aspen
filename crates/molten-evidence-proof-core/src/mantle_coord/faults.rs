//! Typed errors returned by Mantle GC coordination and Flake-Replay index validation.

/// Typed errors returned by Mantle GC coordination and Flake-Replay index validation.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum MantleCoordError {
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
    InvalidSafeStem {
        field: &'static str,
        value: alloc::string::String,
        detail: &'static str,
    },
    InvalidStorePath {
        field: &'static str,
        path: alloc::string::String,
        detail: &'static str,
    },
    InvalidLease(alloc::string::String),
    InvalidIrohTicket {
        detail: &'static str,
    },
    DuplicateReplayId(alloc::string::String),
    GenerationFenceOverflow {
        host: alloc::string::String,
    },
    StaleGenerationFence {
        host: alloc::string::String,
        submitted_fence: u64,
        required_min_fence: u64,
    },
    Envelope(molten_preserves_core::kamacite_v2::VeinEnvelopeError),
    MalformedEnvelopePayload(&'static str),
}

impl core::fmt::Display for MantleCoordError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::InvalidSchema { expected, actual } => {
                write!(formatter, "invalid schema: expected {expected}, got `{actual}`")
            }
            Self::EmptyField(field) => write!(formatter, "required field `{field}` must not be empty"),
            Self::EmptyNonClaims => formatter.write_str("`non_claims` must contain at least one explicit non-claim"),
            Self::BlankNonClaim { index } => {
                write!(formatter, "`non_claims[{index}]` must not be empty or whitespace")
            }
            Self::InvalidHexDigest { field, detail } => {
                write!(formatter, "invalid hex digest for `{field}`: {detail}")
            }
            Self::InvalidSafeStem { field, value, detail } => {
                write!(formatter, "invalid safe stem for `{field}` (`{value}`): {detail}")
            }
            Self::InvalidStorePath { field, path, detail } => {
                write!(formatter, "invalid store path for `{field}` (`{path}`): {detail}")
            }
            Self::InvalidLease(detail) => write!(formatter, "invalid mantle GC lease: {detail}"),
            Self::InvalidIrohTicket { detail } => write!(formatter, "invalid iroh_blob_ticket: {detail}"),
            Self::DuplicateReplayId(replay_id) => {
                write!(formatter, "conflicting duplicate replay_id `{replay_id}` in flake-replay index")
            }
            Self::GenerationFenceOverflow { host } => {
                write!(formatter, "host `{host}` GC generation_fence overflow")
            }
            Self::StaleGenerationFence {
                host,
                submitted_fence,
                required_min_fence,
            } => write!(
                formatter,
                "host `{host}` GC generation_fence {submitted_fence} is stale (required >= {required_min_fence})"
            ),
            Self::Envelope(error) => write!(formatter, "canonical Preserves v2 envelope error: {error}"),
            Self::MalformedEnvelopePayload(detail) => {
                write!(formatter, "malformed mantle_coord envelope payload: {detail}")
            }
        }
    }
}

impl From<molten_preserves_core::kamacite_v2::VeinEnvelopeError> for MantleCoordError {
    fn from(error: molten_preserves_core::kamacite_v2::VeinEnvelopeError) -> Self {
        Self::Envelope(error)
    }
}

impl core::error::Error for MantleCoordError {}
