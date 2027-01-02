//! Canonical Preserves request and response envelopes for typed WIT effects.

/// Typed WIT effect request envelope encoded as canonical Preserves.
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EffectRequest {
    KvRead { key: String },
    KvWrite { key: String, value: Vec<u8> },
    DataspaceAssert { assertion: Vec<u8> },
    DataspaceRetract { handle: String },
    TimerSchedule { timer_id: String, wait_ticks: u64 },
    BlobGet { content_ref: String },
    BlobPut { payload: Vec<u8> },
    EmitTelemetry { metric: String, value: u64 },
    Unknown { effect_id: String, payload: Vec<u8> },
}

impl EffectRequest {
    pub const fn required_capability(&self) -> Option<super::types::EffectCapability> {
        match self {
            Self::KvRead { .. } => Some(super::types::EffectCapability::KvRead),
            Self::KvWrite { .. } => Some(super::types::EffectCapability::KvWrite),
            Self::DataspaceAssert { .. } => Some(super::types::EffectCapability::DataspaceAssert),
            Self::DataspaceRetract { .. } => Some(super::types::EffectCapability::DataspaceRetract),
            Self::TimerSchedule { .. } => Some(super::types::EffectCapability::TimerSchedule),
            Self::BlobGet { .. } => Some(super::types::EffectCapability::BlobGet),
            Self::BlobPut { .. } => Some(super::types::EffectCapability::BlobPut),
            Self::EmitTelemetry { .. } => Some(super::types::EffectCapability::EmitTelemetry),
            Self::Unknown { .. } => None,
        }
    }

    pub fn effect_id(&self) -> &str {
        match self {
            Self::KvRead { .. } => super::types::EffectCapability::KvRead.as_str(),
            Self::KvWrite { .. } => super::types::EffectCapability::KvWrite.as_str(),
            Self::DataspaceAssert { .. } => super::types::EffectCapability::DataspaceAssert.as_str(),
            Self::DataspaceRetract { .. } => super::types::EffectCapability::DataspaceRetract.as_str(),
            Self::TimerSchedule { .. } => super::types::EffectCapability::TimerSchedule.as_str(),
            Self::BlobGet { .. } => super::types::EffectCapability::BlobGet.as_str(),
            Self::BlobPut { .. } => super::types::EffectCapability::BlobPut.as_str(),
            Self::EmitTelemetry { .. } => super::types::EffectCapability::EmitTelemetry.as_str(),
            Self::Unknown { effect_id, .. } => effect_id.as_str(),
        }
    }

    pub fn to_iovalue(&self) -> preserves::IOValue {
        molten_preserves_shell::record(super::types::REQUEST_LABEL, vec![
            molten_preserves_shell::string(super::types::EFFECT_REQUEST_SCHEMA),
            molten_preserves_shell::string(self.effect_id()),
            molten_preserves_shell::sequence(match self {
                Self::KvRead { key } => vec![molten_preserves_shell::string(key)],
                Self::KvWrite { key, value } => vec![
                    molten_preserves_shell::string(key),
                    preserves::IOValue::bytes(value.clone()),
                ],
                Self::DataspaceAssert { assertion } => vec![preserves::IOValue::bytes(assertion.clone())],
                Self::DataspaceRetract { handle } => vec![molten_preserves_shell::string(handle)],
                Self::TimerSchedule { timer_id, wait_ticks } => vec![
                    molten_preserves_shell::string(timer_id),
                    molten_preserves_shell::u64_value(*wait_ticks),
                ],
                Self::BlobGet { content_ref } => vec![molten_preserves_shell::string(content_ref)],
                Self::BlobPut { payload } => vec![preserves::IOValue::bytes(payload.clone())],
                Self::EmitTelemetry { metric, value } => vec![
                    molten_preserves_shell::string(metric),
                    molten_preserves_shell::u64_value(*value),
                ],
                Self::Unknown { payload, .. } => vec![preserves::IOValue::bytes(payload.clone())],
            }),
        ])
    }

    pub fn encode_canonical(&self) -> Result<Vec<u8>, super::types::EffectDispatchError> {
        molten_preserves_shell::canonical_bytes(&self.to_iovalue())
            .map_err(|e| super::types::EffectDispatchError::Codec(e.to_string()))
    }

    pub fn decode_canonical(bytes: &[u8], max_bytes: u64) -> Result<Self, super::types::EffectDispatchError> {
        let observed = crate::usize_to_u64(bytes.len());
        if observed > max_bytes {
            return Err(super::types::EffectDispatchError::PayloadLimitExceeded { observed, max_bytes });
        }
        let value = molten_preserves_shell::parse_canonical_bytes(bytes)
            .map_err(|e| super::types::EffectDispatchError::Codec(e.to_string()))?;
        let fields = value.collect_simple_record(super::types::REQUEST_LABEL, Some(3)).ok_or_else(|| {
            super::types::EffectDispatchError::Codec("expected component-effect-request-v1 record".into())
        })?;
        let schema = fields[0]
            .as_string()
            .ok_or_else(|| super::types::EffectDispatchError::Codec("missing request schema string".into()))?;
        if schema.as_ref() != super::types::EFFECT_REQUEST_SCHEMA {
            return Err(super::types::EffectDispatchError::Codec(format!("unsupported schema '{schema}'")));
        }
        let effect_id = fields[1]
            .as_string()
            .ok_or_else(|| super::types::EffectDispatchError::Codec("missing effect_id string".into()))?;
        let args: Vec<_> = fields[2]
            .as_sequence()
            .ok_or_else(|| super::types::EffectDispatchError::Codec("missing request args sequence".into()))?
            .collect();
        debug_assert!(observed <= max_bytes);
        debug_assert_eq!(schema.as_ref(), super::types::EFFECT_REQUEST_SCHEMA);
        super::codec::decode_request_args(effect_id.as_ref(), &args)
    }
}

/// Typed WIT effect response envelope encoded as canonical Preserves.
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EffectResponse {
    KvValue(Option<Vec<u8>>),
    Ack,
    DataspaceHandle(String),
    BlobBytes(Vec<u8>),
    BlobStored { content_ref: String },
}

impl EffectResponse {
    pub fn to_iovalue(&self) -> preserves::IOValue {
        let (tag, payload) = match self {
            Self::KvValue(None) => ("kv-miss", Vec::new()),
            Self::KvValue(Some(bytes)) => ("kv-hit", vec![preserves::IOValue::bytes(bytes.clone())]),
            Self::Ack => ("ack", Vec::new()),
            Self::DataspaceHandle(handle) => ("dataspace-handle", vec![molten_preserves_shell::string(handle)]),
            Self::BlobBytes(bytes) => ("blob-bytes", vec![preserves::IOValue::bytes(bytes.clone())]),
            Self::BlobStored { content_ref } => ("blob-stored", vec![molten_preserves_shell::string(content_ref)]),
        };
        molten_preserves_shell::record(super::types::RESPONSE_LABEL, vec![
            molten_preserves_shell::string(super::types::EFFECT_RESPONSE_SCHEMA),
            molten_preserves_shell::string(tag),
            molten_preserves_shell::sequence(payload),
        ])
    }

    pub fn encode_canonical(&self) -> Result<Vec<u8>, super::types::EffectDispatchError> {
        molten_preserves_shell::canonical_bytes(&self.to_iovalue())
            .map_err(|e| super::types::EffectDispatchError::Codec(e.to_string()))
    }

    pub fn decode_canonical(bytes: &[u8], max_bytes: u64) -> Result<Self, super::types::EffectDispatchError> {
        let observed = crate::usize_to_u64(bytes.len());
        if observed > max_bytes {
            return Err(super::types::EffectDispatchError::PayloadLimitExceeded { observed, max_bytes });
        }
        let value = molten_preserves_shell::parse_canonical_bytes(bytes)
            .map_err(|e| super::types::EffectDispatchError::Codec(e.to_string()))?;
        let fields = value.collect_simple_record(super::types::RESPONSE_LABEL, Some(3)).ok_or_else(|| {
            super::types::EffectDispatchError::Codec("expected component-effect-response-v1 record".into())
        })?;
        let schema = fields[0]
            .as_string()
            .ok_or_else(|| super::types::EffectDispatchError::Codec("missing response schema".into()))?;
        if schema.as_ref() != super::types::EFFECT_RESPONSE_SCHEMA {
            return Err(super::types::EffectDispatchError::Codec(format!("unsupported response schema '{schema}'")));
        }
        let tag = fields[1]
            .as_string()
            .ok_or_else(|| super::types::EffectDispatchError::Codec("missing response tag".into()))?;
        let args_vec: Vec<_> = fields[2]
            .as_sequence()
            .ok_or_else(|| super::types::EffectDispatchError::Codec("missing response args".into()))?
            .collect();
        debug_assert!(observed <= max_bytes);
        debug_assert_eq!(schema.as_ref(), super::types::EFFECT_RESPONSE_SCHEMA);
        super::codec::decode_response_args(tag.as_ref(), args_vec.as_slice())
    }
}
