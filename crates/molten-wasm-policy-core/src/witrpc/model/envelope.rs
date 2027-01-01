/// Closed call-shape taxonomy; only explicitly declared unary calls are admitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum CallShape {
    DeclaredUnary,
    UndeclaredStream,
    UndeclaredFuture,
    ImplicitCancellation,
}

impl CallShape {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DeclaredUnary => "declared-unary",
            Self::UndeclaredStream => "undeclared-stream",
            Self::UndeclaredFuture => "undeclared-future",
            Self::ImplicitCancellation => "implicit-cancellation",
        }
    }
}

/// Wire framing codec classification; `postcard` and unverified raw frames are denied fail-closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum WireCodecKind {
    CanonicalPreservesDualIdentity,
    Postcard,
    RawUnverified,
}

impl WireCodecKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CanonicalPreservesDualIdentity => "canonical-preserves-dual-identity",
            Self::Postcard => "postcard",
            Self::RawUnverified => "raw-unverified",
        }
    }
}

/// Truthful transport provenance distinguishing remote pooled QUIC from local in-process channels.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum TransportProvenance {
    RemoteQuic {
        alpn: alloc::string::String,
        stream_discriminator: [u8; 4],
        caller_endpoint_id: alloc::string::String,
        callee_endpoint_id: alloc::string::String,
        session_ref: alloc::string::String,
        generation: u64,
        is_zero_rtt: bool,
    },
    LocalInProcess {
        caller_instance_id: alloc::string::String,
        callee_instance_id: alloc::string::String,
        channel_ref: alloc::string::String,
        generation: u64,
    },
}

/// Independent dual identity retaining both WIT wire digest and canonical packed Preserves ref.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DualPayloadIdentity {
    pub wit_wire_digest_ref: alloc::string::String,
    pub preserves_ref: alloc::string::String,
    pub payload_bytes: u64,
}

/// Verified Mantle bundle binding for either caller or callee component.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BundleBinding {
    pub component_ref: alloc::string::String,
    pub wit_ref: alloc::string::String,
    pub mantle_bundle_ref: Option<alloc::string::String>,
    pub is_mantle_materialized: bool,
}

/// Retry and deduplication identity; automatic retries MUST be zero.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RetryDedupContext {
    pub operation_id: alloc::string::String,
    pub invocation_id: alloc::string::String,
    pub dedup_key_ref: alloc::string::String,
    pub max_automatic_retries: u32,
}

/// Explicit delivery contract binding logical deadline and concurrency bounds.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DeliveryBinding {
    pub delivery_mode: alloc::string::String,
    pub logical_deadline_ms: u64,
    pub max_concurrent_streams: u32,
}

/// Resource ceiling binding for one typed RPC invocation.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ResourceBinding {
    pub resource_ref: alloc::string::String,
    pub max_request_bytes: u64,
    pub max_response_bytes: u64,
    pub max_fuel: u64,
}
