#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod schemas {
    pub const CONTENT_ADAPTER_PROFILE_SCHEMA: &str = "molten.content-store-adapter.profile.v1";
    pub const CONTENT_COMMAND_SCHEMA: &str = "molten.content-store-adapter.command.v1";
    pub const CONTENT_EVENT_SCHEMA: &str = "molten.content-store-adapter.event.v1";
    pub const CONTENT_PARTIAL_STATE_SCHEMA: &str = "molten.content-store-adapter.partial-state.v1";
    pub const CONTENT_STATUS_SCHEMA: &str = "molten.content-store-adapter.status.v1";
    pub const CONTENT_PROTECTION_AUTHORITY_SCHEMA: &str = "molten.content-store-adapter.protection-authority.v1";

    pub(crate) const CONTENT_ADJACENT_PAIR_WIDTH: usize = 2;
    const REQUIRED_NON_CLAIM_COUNT: usize = 7;

    pub const REQUIRED_CONTENT_NON_CLAIMS: [ContentNonClaim; REQUIRED_NON_CLAIM_COUNT] = [
        ContentNonClaim::BackendHintIsNotIdentity,
        ContentNonClaim::TransportIsNotImportAuthority,
        ContentNonClaim::ProtectionIsNotRetentionAuthority,
        ContentNonClaim::PinIsNotReadAuthority,
        ContentNonClaim::UnprotectIsNotDeleteAuthority,
        ContentNonClaim::AvailabilityIsNotExecutionAuthority,
        ContentNonClaim::VerificationIsNotProvenance,
    ];

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum ContentNonClaim {
        BackendHintIsNotIdentity,
        TransportIsNotImportAuthority,
        ProtectionIsNotRetentionAuthority,
        PinIsNotReadAuthority,
        UnprotectIsNotDeleteAuthority,
        AvailabilityIsNotExecutionAuthority,
        VerificationIsNotProvenance,
    }

    impl ContentNonClaim {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::BackendHintIsNotIdentity => "backend-hint-is-not-identity",
                Self::TransportIsNotImportAuthority => "transport-is-not-import-authority",
                Self::ProtectionIsNotRetentionAuthority => "protection-is-not-retention-authority",
                Self::PinIsNotReadAuthority => "pin-is-not-read-authority",
                Self::UnprotectIsNotDeleteAuthority => "unprotect-is-not-delete-authority",
                Self::AvailabilityIsNotExecutionAuthority => "availability-is-not-execution-authority",
                Self::VerificationIsNotProvenance => "verification-is-not-provenance",
            }
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ContentAdapterClass {
    CapabilityLocal,
    RedbIndexed,
    IrohBlobs,
    ObjectStorage,
    DeterministicSimulation,
}

impl ContentAdapterClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CapabilityLocal => "capability-local",
            Self::RedbIndexed => "redb-indexed",
            Self::IrohBlobs => "iroh-blobs",
            Self::ObjectStorage => "object-storage",
            Self::DeterministicSimulation => "deterministic-simulation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ContentCapability {
    StreamingPut,
    StreamingGet,
    VerifiedRange,
    Availability,
    Import,
    Export,
    Protection,
    DurableCompletion,
}

impl ContentCapability {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StreamingPut => "streaming-put",
            Self::StreamingGet => "streaming-get",
            Self::VerifiedRange => "verified-range",
            Self::Availability => "availability",
            Self::Import => "import",
            Self::Export => "export",
            Self::Protection => "protection",
            Self::DurableCompletion => "durable-completion",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentResourceBounds {
    pub max_total_bytes: u64,
    pub max_chunk_count: usize,
    pub max_chunk_bytes: u64,
    pub max_range_bytes: u64,
    pub max_concurrent_operations: usize,
    pub max_queued_bytes: u64,
    pub max_memory_bytes: u64,
    pub max_deadline_ticks: u64,
    pub max_retries: u32,
    pub max_events: usize,
    pub max_status_entries: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentAdapterProfile {
    pub schema: String,
    pub profile_id: String,
    pub profile_ref: String,
    pub class: ContentAdapterClass,
    pub capabilities: Vec<ContentCapability>,
    pub bounds: ContentResourceBounds,
    pub supported_transforms: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub non_claims: Vec<ContentNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentChunkDescriptor {
    pub chunk_ref: String,
    pub length_bytes: u64,
    pub position: usize,
    pub transform: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentManifestDescriptor {
    pub manifest_ref: String,
    pub total_length_bytes: u64,
    pub chunker: String,
    pub chunk_size_bytes: u64,
    pub metadata_ref: String,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub chunks: Vec<ContentChunkDescriptor>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ContentOperation {
    Put,
    Get,
    RangeRead,
    Availability,
    Import,
    Export,
    Protect,
    Unprotect,
    Cancel,
}

impl ContentOperation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Put => "put",
            Self::Get => "get",
            Self::RangeRead => "range-read",
            Self::Availability => "availability",
            Self::Import => "import",
            Self::Export => "export",
            Self::Protect => "protect",
            Self::Unprotect => "unprotect",
            Self::Cancel => "cancel",
        }
    }

    pub const fn required_capability(self) -> Option<ContentCapability> {
        match self {
            Self::Put => Some(ContentCapability::StreamingPut),
            Self::Get => Some(ContentCapability::StreamingGet),
            Self::RangeRead => Some(ContentCapability::VerifiedRange),
            Self::Availability => Some(ContentCapability::Availability),
            Self::Import => Some(ContentCapability::Import),
            Self::Export => Some(ContentCapability::Export),
            Self::Protect | Self::Unprotect => Some(ContentCapability::Protection),
            Self::Cancel => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentRange {
    pub offset_bytes: u64,
    pub length_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentCommand {
    pub schema: String,
    pub operation_ref: String,
    pub adapter_ref: String,
    pub operation: ContentOperation,
    pub manifest_ref: String,
    pub range: Option<ContentRange>,
    pub expected_bytes: u64,
    pub expected_chunks: usize,
    pub submitted_tick: u64,
    pub deadline_tick: u64,
    pub retry_count: u32,
    pub cancelled: bool,
    pub policy_refs: Vec<String>,
}

pub use schemas::*;
