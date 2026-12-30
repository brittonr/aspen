//! Canonical Preserves request and response envelopes for typed WIT effects.

use preserves::IOValue;

use super::codec::decode_request_args;
use super::codec::decode_response_args;
use super::types::EFFECT_REQUEST_SCHEMA;
use super::types::EFFECT_RESPONSE_SCHEMA;
use super::types::EffectCapability;
use super::types::EffectDispatchError;
use super::types::REQUEST_LABEL;
use super::types::RESPONSE_LABEL;

/// Typed WIT effect request envelope encoded as canonical Preserves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectRequest {
    KvRead { key: String },
    KvWrite { key: String, value: Vec<u8> },
    DataspaceAssert { assertion: Vec<u8> },
    DataspaceRetract { handle: String },
    TimerSchedule { timer_id: String, delay_ticks: u64 },
    BlobGet { content_ref: String },
    BlobPut { payload: Vec<u8> },
    EmitTelemetry { metric: String, value: u64 },
    Unknown { effect_id: String, payload: Vec<u8> },
}

impl EffectRequest {
    pub const fn required_capability(&self) -> Option<EffectCapability> {
        match self {
            Self::KvRead { .. } => Some(EffectCapability::KvRead),
            Self::KvWrite { .. } => Some(EffectCapability::KvWrite),
            Self::DataspaceAssert { .. } => Some(EffectCapability::DataspaceAssert),
            Self::DataspaceRetract { .. } => Some(EffectCapability::DataspaceRetract),
            Self::TimerSchedule { .. } => Some(EffectCapability::TimerSchedule),
            Self::BlobGet { .. } => Some(EffectCapability::BlobGet),
            Self::BlobPut { .. } => Some(EffectCapability::BlobPut),
            Self::EmitTelemetry { .. } => Some(EffectCapability::EmitTelemetry),
            Self::Unknown { .. } => None,
        }
    }

    pub fn effect_id(&self) -> &str {
        match self {
            Self::KvRead { .. } => EffectCapability::KvRead.as_str(),
            Self::KvWrite { .. } => EffectCapability::KvWrite.as_str(),
            Self::DataspaceAssert { .. } => EffectCapability::DataspaceAssert.as_str(),
            Self::DataspaceRetract { .. } => EffectCapability::DataspaceRetract.as_str(),
            Self::TimerSchedule { .. } => EffectCapability::TimerSchedule.as_str(),
            Self::BlobGet { .. } => EffectCapability::BlobGet.as_str(),
            Self::BlobPut { .. } => EffectCapability::BlobPut.as_str(),
            Self::EmitTelemetry { .. } => EffectCapability::EmitTelemetry.as_str(),
            Self::Unknown { effect_id, .. } => effect_id.as_str(),
        }
    }

    pub fn to_iovalue(&self) -> IOValue {
        let args = match self {
            Self::KvRead { key } => vec![molten_preserves_shell::string(key)],
            Self::KvWrite { key, value } => vec![molten_preserves_shell::string(key), IOValue::bytes(value.clone())],
            Self::DataspaceAssert { assertion } => vec![IOValue::bytes(assertion.clone())],
            Self::DataspaceRetract { handle } => vec![molten_preserves_shell::string(handle)],
            Self::TimerSchedule { timer_id, delay_ticks } => vec![
                molten_preserves_shell::string(timer_id),
                molten_preserves_shell::u64_value(*delay_ticks),
            ],
            Self::BlobGet { content_ref } => vec![molten_preserves_shell::string(content_ref)],
            Self::BlobPut { payload } => vec![IOValue::bytes(payload.clone())],
            Self::EmitTelemetry { metric, value } => vec![
                molten_preserves_shell::string(metric),
                molten_preserves_shell::u64_value(*value),
            ],
            Self::Unknown { payload, .. } => vec![IOValue::bytes(payload.clone())],
        };
        molten_preserves_shell::record(REQUEST_LABEL, vec![
            molten_preserves_shell::string(EFFECT_REQUEST_SCHEMA),
            molten_preserves_shell::string(self.effect_id()),
            molten_preserves_shell::sequence(args),
        ])
    }

    pub fn encode_canonical(&self) -> Result<Vec<u8>, EffectDispatchError> {
        molten_preserves_shell::canonical_bytes(&self.to_iovalue())
            .map_err(|e| EffectDispatchError::Codec(e.to_string()))
    }

    pub fn decode_canonical(bytes: &[u8], max_bytes: u64) -> Result<Self, EffectDispatchError> {
        let observed = crate::usize_to_u64(bytes.len());
        if observed > max_bytes {
            return Err(EffectDispatchError::PayloadLimitExceeded {
                observed,
                limit: max_bytes,
            });
        }
        let value = molten_preserves_shell::parse_canonical_bytes(bytes)
            .map_err(|e| EffectDispatchError::Codec(e.to_string()))?;
        let fields = value
            .collect_simple_record(REQUEST_LABEL, Some(3))
            .ok_or_else(|| EffectDispatchError::Codec("expected component-effect-request-v1 record".into()))?;
        let schema = fields[0]
            .as_string()
            .ok_or_else(|| EffectDispatchError::Codec("missing request schema string".into()))?;
        if schema.as_ref() != EFFECT_REQUEST_SCHEMA {
            return Err(EffectDispatchError::Codec(format!("unsupported schema '{schema}'")));
        }
        let effect_id =
            fields[1].as_string().ok_or_else(|| EffectDispatchError::Codec("missing effect_id string".into()))?;
        let args: Vec<_> = fields[2]
            .as_sequence()
            .ok_or_else(|| EffectDispatchError::Codec("missing request args sequence".into()))?
            .collect();
        decode_request_args(effect_id.as_ref(), &args)
    }
}

/// Typed WIT effect response envelope encoded as canonical Preserves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectResponse {
    KvValue(Option<Vec<u8>>),
    Ack,
    DataspaceHandle(String),
    BlobBytes(Vec<u8>),
    BlobStored { content_ref: String },
}

impl EffectResponse {
    pub fn to_iovalue(&self) -> IOValue {
        let (tag, payload) = match self {
            Self::KvValue(None) => ("kv-miss", Vec::new()),
            Self::KvValue(Some(bytes)) => ("kv-hit", vec![IOValue::bytes(bytes.clone())]),
            Self::Ack => ("ack", Vec::new()),
            Self::DataspaceHandle(handle) => ("dataspace-handle", vec![molten_preserves_shell::string(handle)]),
            Self::BlobBytes(bytes) => ("blob-bytes", vec![IOValue::bytes(bytes.clone())]),
            Self::BlobStored { content_ref } => ("blob-stored", vec![molten_preserves_shell::string(content_ref)]),
        };
        molten_preserves_shell::record(RESPONSE_LABEL, vec![
            molten_preserves_shell::string(EFFECT_RESPONSE_SCHEMA),
            molten_preserves_shell::string(tag),
            molten_preserves_shell::sequence(payload),
        ])
    }

    pub fn encode_canonical(&self) -> Result<Vec<u8>, EffectDispatchError> {
        molten_preserves_shell::canonical_bytes(&self.to_iovalue())
            .map_err(|e| EffectDispatchError::Codec(e.to_string()))
    }

    pub fn decode_canonical(bytes: &[u8], max_bytes: u64) -> Result<Self, EffectDispatchError> {
        let observed = crate::usize_to_u64(bytes.len());
        if observed > max_bytes {
            return Err(EffectDispatchError::PayloadLimitExceeded {
                observed,
                limit: max_bytes,
            });
        }
        let value = molten_preserves_shell::parse_canonical_bytes(bytes)
            .map_err(|e| EffectDispatchError::Codec(e.to_string()))?;
        let fields = value
            .collect_simple_record(RESPONSE_LABEL, Some(3))
            .ok_or_else(|| EffectDispatchError::Codec("expected component-effect-response-v1 record".into()))?;
        let schema =
            fields[0].as_string().ok_or_else(|| EffectDispatchError::Codec("missing response schema".into()))?;
        if schema.as_ref() != EFFECT_RESPONSE_SCHEMA {
            return Err(EffectDispatchError::Codec(format!("unsupported response schema '{schema}'")));
        }
        let tag = fields[1].as_string().ok_or_else(|| EffectDispatchError::Codec("missing response tag".into()))?;
        let args_vec: Vec<_> = fields[2]
            .as_sequence()
            .ok_or_else(|| EffectDispatchError::Codec("missing response args".into()))?
            .collect();
        decode_response_args(tag.as_ref(), args_vec.as_slice())
    }
}
