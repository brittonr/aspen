use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolHandlerDescriptor {
    pub alpn: String,
    pub handler_kind: String,
    pub owner_namespace: String,
    pub handler_profile: String,
    pub generation: u64,
    pub authority_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub drain_policy: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProtocolRegistry {
    pub handlers: std::collections::BTreeMap<String, ProtocolHandlerDescriptor>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouterOperationInput {
    pub operation: String,
    pub alpn: String,
    pub handler_kind: String,
    pub owner_namespace: String,
    pub handler_profile: String,
    pub generation: u64,
    pub prior_generation: Option<u64>,
    pub authority_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub shutdown_evidence_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouterDecision {
    pub decision: String,
    pub operation: String,
    pub alpn: String,
    pub outcome: String,
    pub generation: Option<u64>,
    pub previous_generation: Option<u64>,
    pub diagnostics: Vec<String>,
    pub registry: ProtocolRegistry,
    pub registry_entry_ref: Option<String>,
    pub receipt_value: preserves::IOValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FramedEnvelopeLimits {
    pub max_frame_bytes: u64,
    pub max_frames_per_session: u64,
    pub max_outstanding_frames: u64,
}

impl Default for FramedEnvelopeLimits {
    fn default() -> Self {
        Self {
            max_frame_bytes: MAX_FRAME_BYTES,
            max_frames_per_session: MAX_SESSION_FRAMES,
            max_outstanding_frames: MAX_SESSION_FRAMES,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FramedEnvelopeInput {
    pub alpn: String,
    pub peer: String,
    pub node: String,
    pub stream_id: String,
    pub sequence: u64,
    pub declared_length_bytes: u64,
    pub declared_envelope_ref: String,
    pub envelope_bytes: Vec<u8>,
    pub limit_profile_ref: String,
    pub authority_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub limits: FramedEnvelopeLimits,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FramedEnvelopeDecision {
    pub decision: String,
    pub alpn: String,
    pub peer: String,
    pub node: String,
    pub stream_id: String,
    pub sequence: u64,
    pub declared_envelope_ref: String,
    pub actual_envelope_ref: Option<String>,
    pub diagnostics: Vec<String>,
    pub receipt_value: preserves::IOValue,
}
