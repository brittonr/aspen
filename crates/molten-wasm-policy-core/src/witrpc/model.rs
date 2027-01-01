//! Pure data model for `molten-fabric-wit-rpc-v1` planning, denial receipts, and transcripts.
// r[impl molten.component_rpc.wasmtime49_pooled_wit_rpc]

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

/// Basalt/UCAN authority binding verified before any callee instantiation or dispatch.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AuthorityBinding {
    pub policy_ref: alloc::string::String,
    pub ucan_token_ref: alloc::string::String,
    pub holder_signature_ref: alloc::string::String,
    pub nonce_ref: alloc::string::String,
    pub is_revoked: bool,
    pub is_expired: bool,
}

/// Declared WIT interface and method scope for an RPC invocation.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MethodScope {
    pub wit_package: alloc::string::String,
    pub wit_interface: alloc::string::String,
    pub method_name: alloc::string::String,
    pub call_shape: CallShape,
}

/// Complete pre-effect admission request for a remote or local `molten-fabric-wit-rpc-v1` call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanRequest {
    pub profile_id: alloc::string::String,
    pub transport: TransportProvenance,
    pub codec: WireCodecKind,
    pub caller: BundleBinding,
    pub callee: BundleBinding,
    pub method_scope: MethodScope,
    pub admitted_methods: alloc::vec::Vec<alloc::string::String>,
    pub authority: AuthorityBinding,
    pub resources: ResourceBinding,
    pub delivery: DeliveryBinding,
    pub retry_dedup: RetryDedupContext,
    pub request_identity: DualPayloadIdentity,
    pub replay_context_ref: alloc::string::String,
}

/// Deterministic, admitted RPC execution plan carrying canonical identity over all bindings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExecutionPlan {
    pub profile_id: alloc::string::String,
    pub plan_ref: alloc::string::String,
    pub transport: TransportProvenance,
    pub caller_component_ref: alloc::string::String,
    pub callee_component_ref: alloc::string::String,
    pub wit_interface: alloc::string::String,
    pub method_name: alloc::string::String,
    pub request_identity: DualPayloadIdentity,
    pub resources: ResourceBinding,
    pub delivery: DeliveryBinding,
    pub retry_dedup: RetryDedupContext,
    pub policy_ref: alloc::string::String,
    pub authority_ref: alloc::string::String,
    pub replay_context_ref: alloc::string::String,
}

/// Closed denial taxonomy for `molten-fabric-wit-rpc-v1` admission, transcript, and telemetry
/// checks.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum DenialClass {
    RetiredProfileDenied,
    InvalidProfile,
    CrossAlpnDispatchDenied,
    InvalidStreamDiscriminator,
    ZeroRttDenied,
    UnsupportedCodec,
    LooseArtifactDenied,
    UndeclaredCallShape,
    UnadmittedMethod,
    AuthorityDenied,
    ResourceLimitDenied,
    DeliveryContractDenied,
    RetryPolicyDenied,
    InvalidEvidenceRef,
    TranscriptTampered,
    TranscriptBindingMismatch,
    TranscriptSequenceMismatch,
    TelemetryRedactionDenied,
}

impl DenialClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RetiredProfileDenied => "retired-profile-denied",
            Self::InvalidProfile => "invalid-profile",
            Self::CrossAlpnDispatchDenied => "cross-alpn-dispatch-denied",
            Self::InvalidStreamDiscriminator => "invalid-stream-discriminator",
            Self::ZeroRttDenied => "zero-rtt-denied",
            Self::UnsupportedCodec => "unsupported-codec",
            Self::LooseArtifactDenied => "loose-artifact-denied",
            Self::UndeclaredCallShape => "undeclared-call-shape",
            Self::UnadmittedMethod => "unadmitted-method",
            Self::AuthorityDenied => "authority-denied",
            Self::ResourceLimitDenied => "resource-limit-denied",
            Self::DeliveryContractDenied => "delivery-contract-denied",
            Self::RetryPolicyDenied => "retry-policy-denied",
            Self::InvalidEvidenceRef => "invalid-evidence-ref",
            Self::TranscriptTampered => "transcript-tampered",
            Self::TranscriptBindingMismatch => "transcript-binding-mismatch",
            Self::TranscriptSequenceMismatch => "transcript-sequence-mismatch",
            Self::TelemetryRedactionDenied => "telemetry-redaction-denied",
        }
    }
}

/// Canonical denial receipt emitted whenever `molten-fabric-wit-rpc-v1` fails closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DenialReceipt {
    pub schema_id: alloc::string::String,
    pub class: DenialClass,
    pub detail: alloc::string::String,
    pub receipt_ref: alloc::string::String,
}

impl core::fmt::Display for DenialReceipt {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(formatter, "{} ({}): {}", self.class.as_str(), self.receipt_ref, self.detail)
    }
}

impl core::error::Error for DenialReceipt {}

/// Terminal or uncertain outcome recorded in a canonical RPC transcript.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum TranscriptOutcome {
    Completed,
    Denied,
    Uncertain,
}

impl TranscriptOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Denied => "denied",
            Self::Uncertain => "uncertain",
        }
    }
}

/// Replayable canonical RPC transcript binding every identity, resource, delivery, retry/dedup,
/// and truthful transport provenance field.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TranscriptRecord {
    pub schema_id: alloc::string::String,
    pub profile_id: alloc::string::String,
    pub plan_ref: alloc::string::String,
    pub transport: TransportProvenance,
    pub caller_component_ref: alloc::string::String,
    pub callee_component_ref: alloc::string::String,
    pub wit_interface: alloc::string::String,
    pub method_name: alloc::string::String,
    pub call_shape: CallShape,
    pub request_identity: DualPayloadIdentity,
    pub response_identity: Option<DualPayloadIdentity>,
    pub resources: ResourceBinding,
    pub delivery: DeliveryBinding,
    pub retry_dedup: RetryDedupContext,
    pub policy_ref: alloc::string::String,
    pub authority_ref: alloc::string::String,
    pub replay_context_ref: alloc::string::String,
    pub sequence: u64,
    pub outcome: TranscriptOutcome,
    pub non_claims: alloc::vec::Vec<alloc::string::String>,
}
