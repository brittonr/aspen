//! Canonical packed Preserves request envelope for `molten.wasm.component.effects.v1`.

use alloc::string::ToString;

const REQUEST_RECORD_LABEL: &str = "component-effect-request-v1";

/// Canonical profile identifier for the typed WIT effect runtime.
pub const EFFECT_RUNTIME_PROFILE_ID: &str = crate::component::profile::HOST_PROFILE_ID;
/// Canonical schema identifier for typed WIT effect requests.
pub const EFFECT_REQUEST_SCHEMA: &str = "molten.component-effect-request.v1";
/// Canonical schema identifier for typed WIT effect responses.
pub const EFFECT_RESPONSE_SCHEMA: &str = "molten.component-effect-response.v1";
/// Canonical schema identifier for deterministic effect audit receipts.
pub const EFFECT_AUDIT_RECEIPT_SCHEMA: &str = "molten.component-effect-audit-receipt.v1";

/// Typed WIT effect request envelope for `molten.wasm.component.effects.v1`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EffectRequest {
    KvRead {
        key: alloc::string::String,
    },
    KvWrite {
        key: alloc::string::String,
        value: alloc::vec::Vec<u8>,
    },
    DataspaceAssert {
        assertion: alloc::vec::Vec<u8>,
    },
    DataspaceRetract {
        handle: alloc::string::String,
    },
    TimerSchedule {
        timer_id: alloc::string::String,
        wait_ticks: u64,
    },
    BlobGet {
        content_ref: alloc::string::String,
    },
    BlobPut {
        payload: alloc::vec::Vec<u8>,
    },
    EmitTelemetry {
        metric: alloc::string::String,
        value: u64,
    },
    /// Explicitly captures any undeclared/unknown wire effect so dispatch always fails closed.
    Unknown {
        effect_id: alloc::string::String,
        payload: alloc::vec::Vec<u8>,
    },
}

impl EffectRequest {
    /// Returns the required capability, or `None` for undeclared effects (which fail closed).
    pub const fn required_capability(&self) -> Option<super::EffectCapability> {
        match self {
            Self::KvRead { .. } => Some(super::EffectCapability::KvRead),
            Self::KvWrite { .. } => Some(super::EffectCapability::KvWrite),
            Self::DataspaceAssert { .. } => Some(super::EffectCapability::DataspaceAssert),
            Self::DataspaceRetract { .. } => Some(super::EffectCapability::DataspaceRetract),
            Self::TimerSchedule { .. } => Some(super::EffectCapability::TimerSchedule),
            Self::BlobGet { .. } => Some(super::EffectCapability::BlobGet),
            Self::BlobPut { .. } => Some(super::EffectCapability::BlobPut),
            Self::EmitTelemetry { .. } => Some(super::EffectCapability::EmitTelemetry),
            Self::Unknown { .. } => None,
        }
    }

    /// Canonical wire effect identifier.
    pub fn effect_id(&self) -> &str {
        match self {
            Self::KvRead { .. } => super::EffectCapability::KvRead.as_str(),
            Self::KvWrite { .. } => super::EffectCapability::KvWrite.as_str(),
            Self::DataspaceAssert { .. } => super::EffectCapability::DataspaceAssert.as_str(),
            Self::DataspaceRetract { .. } => super::EffectCapability::DataspaceRetract.as_str(),
            Self::TimerSchedule { .. } => super::EffectCapability::TimerSchedule.as_str(),
            Self::BlobGet { .. } => super::EffectCapability::BlobGet.as_str(),
            Self::BlobPut { .. } => super::EffectCapability::BlobPut.as_str(),
            Self::EmitTelemetry { .. } => super::EffectCapability::EmitTelemetry.as_str(),
            Self::Unknown { effect_id, .. } => effect_id.as_str(),
        }
    }

    /// Encodes the request as a canonical packed Preserves value.
    pub fn to_packed(&self) -> molten_preserves_core::model::PackedValue {
        let variant_fields = match self {
            Self::KvRead { key } => alloc::vec![molten_preserves_core::build::string(key)],
            Self::KvWrite { key, value } => alloc::vec![
                molten_preserves_core::build::string(key),
                molten_preserves_core::model::PackedValue::ByteString(value.clone()),
            ],
            Self::DataspaceAssert { assertion } => {
                alloc::vec![molten_preserves_core::model::PackedValue::ByteString(assertion.clone())]
            }
            Self::DataspaceRetract { handle } => alloc::vec![molten_preserves_core::build::string(handle)],
            Self::TimerSchedule { timer_id, wait_ticks } => alloc::vec![
                molten_preserves_core::build::string(timer_id),
                molten_preserves_core::build::u64_value(*wait_ticks),
            ],
            Self::BlobGet { content_ref } => alloc::vec![molten_preserves_core::build::string(content_ref)],
            Self::BlobPut { payload } => {
                alloc::vec![molten_preserves_core::model::PackedValue::ByteString(payload.clone())]
            }
            Self::EmitTelemetry { metric, value } => alloc::vec![
                molten_preserves_core::build::string(metric),
                molten_preserves_core::build::u64_value(*value),
            ],
            Self::Unknown { payload, .. } => {
                alloc::vec![molten_preserves_core::model::PackedValue::ByteString(payload.clone())]
            }
        };
        debug_assert!(!self.effect_id().is_empty());
        debug_assert!(variant_fields.len() <= 2);
        molten_preserves_core::build::record(REQUEST_RECORD_LABEL, alloc::vec![
            molten_preserves_core::build::string(super::EFFECT_REQUEST_SCHEMA),
            molten_preserves_core::build::string(self.effect_id()),
            molten_preserves_core::build::sequence(variant_fields),
        ])
    }

    /// Encodes the request into canonical packed Preserves wire bytes.
    pub fn encode_canonical(&self) -> alloc::vec::Vec<u8> {
        molten_preserves_core::writer::encode_canonical(&self.to_packed())
    }

    /// Computes the canonical `blake3:` content reference of this request.
    pub fn content_ref(&self) -> alloc::string::String {
        crate::refs::content_ref(&self.encode_canonical())
    }

    /// Decodes a canonical packed Preserves wire request subject to `max_bytes`.
    pub fn decode_canonical(bytes: &[u8], max_bytes: u64) -> Result<Self, super::EffectCodecError> {
        let value = super::reply::decode_bounded(bytes, max_bytes)?;
        let fields = super::reply::expect_record(&value, REQUEST_RECORD_LABEL, 3)?;
        let schema = super::reply::expect_string(&fields[0], "request.schema")?;
        if schema != super::EFFECT_REQUEST_SCHEMA {
            return Err(super::EffectCodecError::InvalidEnvelope(alloc::format!(
                "unsupported request schema '{schema}'"
            )));
        }
        let effect_id = super::reply::expect_string(&fields[1], "request.effect_id")?;
        let args = super::reply::expect_sequence(&fields[2], "request.args")?;
        decode_request_variant(effect_id, args)
    }
}

fn decode_request_variant(
    effect_id: &str,
    args: &[molten_preserves_core::model::PackedValue],
) -> Result<EffectRequest, super::EffectCodecError> {
    match effect_id {
        "kv.read" => {
            super::reply::expect_arity(args, 1, "kv.read")?;
            Ok(EffectRequest::KvRead {
                key: super::reply::expect_string(&args[0], "kv.read.key")?.to_string(),
            })
        }
        "kv.write" => {
            super::reply::expect_arity(args, 2, "kv.write")?;
            Ok(EffectRequest::KvWrite {
                key: super::reply::expect_string(&args[0], "kv.write.key")?.to_string(),
                value: super::reply::expect_bytes(&args[1], "kv.write.value")?.to_vec(),
            })
        }
        "dataspace.assert" => {
            super::reply::expect_arity(args, 1, "dataspace.assert")?;
            Ok(EffectRequest::DataspaceAssert {
                assertion: super::reply::expect_bytes(&args[0], "dataspace.assert.assertion")?.to_vec(),
            })
        }
        "dataspace.retract" => {
            super::reply::expect_arity(args, 1, "dataspace.retract")?;
            Ok(EffectRequest::DataspaceRetract {
                handle: super::reply::expect_string(&args[0], "dataspace.retract.handle")?.to_string(),
            })
        }
        "timer.schedule" => {
            super::reply::expect_arity(args, 2, "timer.schedule")?;
            Ok(EffectRequest::TimerSchedule {
                timer_id: super::reply::expect_string(&args[0], "timer.schedule.timer_id")?.to_string(),
                wait_ticks: super::reply::expect_u64(&args[1], "timer.schedule.delay_ticks")?,
            })
        }
        "blob.get" => {
            super::reply::expect_arity(args, 1, "blob.get")?;
            Ok(EffectRequest::BlobGet {
                content_ref: super::reply::expect_string(&args[0], "blob.get.content_ref")?.to_string(),
            })
        }
        "blob.put" => {
            super::reply::expect_arity(args, 1, "blob.put")?;
            Ok(EffectRequest::BlobPut {
                payload: super::reply::expect_bytes(&args[0], "blob.put.payload")?.to_vec(),
            })
        }
        "telemetry.emit" => {
            super::reply::expect_arity(args, 2, "telemetry.emit")?;
            Ok(EffectRequest::EmitTelemetry {
                metric: super::reply::expect_string(&args[0], "telemetry.emit.metric")?.to_string(),
                value: super::reply::expect_u64(&args[1], "telemetry.emit.value")?,
            })
        }
        other => Ok(decode_unknown_request(other, args)),
    }
}

fn decode_unknown_request(effect_id: &str, args: &[molten_preserves_core::model::PackedValue]) -> EffectRequest {
    type PackedValue = molten_preserves_core::model::PackedValue;
    let payload = args
        .first()
        .and_then(|v| match v {
            PackedValue::ByteString(b) => Some(b.clone()),
            PackedValue::Boolean(_)
            | PackedValue::Double(_)
            | PackedValue::SignedInteger(_)
            | PackedValue::String(_)
            | PackedValue::Symbol(_)
            | PackedValue::Record(_)
            | PackedValue::Sequence(_)
            | PackedValue::Set(_)
            | PackedValue::Dictionary(_)
            | PackedValue::Embedded(_) => None,
        })
        .unwrap_or_default();
    debug_assert!(!effect_id.is_empty());
    if args.is_empty() {
        debug_assert!(payload.is_empty());
    }
    EffectRequest::Unknown {
        effect_id: effect_id.to_string(),
        payload,
    }
}
