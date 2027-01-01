use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ContentTerminal {
    Accepted,
    Streaming,
    Verified,
    Durable,
    Cancelled,
    Retryable,
    Failed,
    Uncertain,
    Denied,
}

impl ContentTerminal {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Streaming => "streaming",
            Self::Verified => "verified",
            Self::Durable => "durable",
            Self::Cancelled => "cancelled",
            Self::Retryable => "retryable",
            Self::Failed => "failed",
            Self::Uncertain => "uncertain",
            Self::Denied => "denied",
        }
    }

    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Verified
                | Self::Durable
                | Self::Cancelled
                | Self::Retryable
                | Self::Failed
                | Self::Uncertain
                | Self::Denied
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ContentFailure {
    CorruptChunk,
    TruncatedChunk,
    ReorderedChunk,
    UnexpectedChunk,
    StaleTicket,
    UnsupportedTransform,
    RootEscape,
    Overload,
    ProviderThrottle,
    PermissionDenied,
    Timeout,
    TransportDisconnected,
    AdapterFailure,
}

impl ContentFailure {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CorruptChunk => "corrupt-chunk",
            Self::TruncatedChunk => "truncated-chunk",
            Self::ReorderedChunk => "reordered-chunk",
            Self::UnexpectedChunk => "unexpected-chunk",
            Self::StaleTicket => "stale-ticket",
            Self::UnsupportedTransform => "unsupported-transform",
            Self::RootEscape => "root-escape",
            Self::Overload => "overload",
            Self::ProviderThrottle => "provider-throttle",
            Self::PermissionDenied => "permission-denied",
            Self::Timeout => "timeout",
            Self::TransportDisconnected => "transport-disconnected",
            Self::AdapterFailure => "adapter-failure",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentPartialState {
    pub schema: String,
    pub operation_ref: String,
    pub manifest_ref: String,
    pub profile_ref: String,
    pub generation: u64,
    pub terminal: ContentTerminal,
    pub verified_chunk_refs: Vec<String>,
    pub missing_chunk_refs: Vec<String>,
    pub verified_bytes: u64,
    pub event_count: usize,
    pub last_sequence: Option<u64>,
    pub failure: Option<ContentFailure>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentChunkObservation {
    pub operation_ref: String,
    pub manifest_ref: String,
    pub sequence: u64,
    pub chunk_ref: String,
    pub position: usize,
    pub observed_content_ref: String,
    pub observed_length_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentEvent {
    pub schema: String,
    pub operation_ref: String,
    pub manifest_ref: String,
    pub sequence: u64,
    pub terminal: ContentTerminal,
    pub chunk_ref: Option<String>,
    pub observed_bytes: u64,
    pub failure: Option<ContentFailure>,
    pub evidence_refs: Vec<String>,
    pub non_claims: Vec<ContentNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentPreflight {
    pub terminal: ContentTerminal,
    pub required_chunk_refs: Vec<String>,
    pub issues: Vec<ContentIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentAdapterStatus {
    pub schema: String,
    pub profile_ref: String,
    pub class: ContentAdapterClass,
    pub generation: u64,
    pub active_operations: usize,
    pub queued_bytes: u64,
    pub terminal_counts: Vec<(ContentTerminal, u64)>,
    pub backend_hint_ref: Option<String>,
    pub issues: Vec<ContentIssue>,
    pub non_claims: Vec<ContentNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentProtectionAuthority {
    pub schema: String,
    pub operation_ref: String,
    pub manifest_ref: String,
    pub retention_policy_ref: String,
    pub canonical_pin_ref: Option<String>,
    pub read_authority_ref: Option<String>,
    pub deletion_gate_ref: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentAuthorityDecision {
    Admit,
    Deny,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum ContentIssue {
    SchemaMismatch(&'static str),
    EmptyField(&'static str),
    MalformedToken(&'static str),
    MalformedRef(&'static str),
    ZeroBound(&'static str),
    DuplicateValue(&'static str),
    MissingNonClaim(&'static str),
    ProfileMismatch,
    AdapterMismatch,
    ManifestMismatch,
    UnsupportedCapability,
    UnsupportedTransform(String),
    TotalBytesExceeded,
    ChunkCountExceeded,
    ChunkBytesExceeded,
    RangeExceeded,
    ConcurrencyExceeded,
    QueueExceeded,
    MemoryExceeded,
    DeadlineExceeded,
    RetryExceeded,
    EventLimitExceeded,
    ArithmeticOverflow,
    Cancelled,
    PartialStateMismatch,
    UnexpectedChunk(String),
    ReorderedChunk(String),
    CorruptChunk(String),
    TruncatedChunk(String),
    DuplicateChunk(String),
    BackendHintCannotReplaceIdentity,
    ProtectionCannotGrantAuthority,
}

// r[impl molten.content_store_adapter.streaming_bounds]
/// Conditional verified-transfer budget, independent of operation and remote inventory size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentTierRecoveryBudget {
    pub max_local_tier_bytes: u64,
    pub minimum_verified_bytes_per_second: u64,
    pub max_rebuild_seconds: u64,
}

impl ContentTierRecoveryBudget {
    pub fn validate(self) -> Result<(), ContentIssue> {
        if self.max_local_tier_bytes == 0
            || self.minimum_verified_bytes_per_second == 0
            || self.max_rebuild_seconds == 0
        {
            return Err(ContentIssue::ZeroBound("local-tier-recovery"));
        }
        let recoverable = self
            .minimum_verified_bytes_per_second
            .checked_mul(self.max_rebuild_seconds)
            .ok_or(ContentIssue::ArithmeticOverflow)?;
        if self.max_local_tier_bytes > recoverable {
            return Err(ContentIssue::TotalBytesExceeded);
        }
        Ok(())
    }
}
