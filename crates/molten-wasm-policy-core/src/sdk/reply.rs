//! Canonical packed Preserves response envelope and bounded decoding helpers.

use alloc::string::ToString;

const MAX_DECODE_DEPTH: u64 = 32;
const MAX_DECODE_NODES: u64 = 4_096;
const MAX_DECODE_ITEMS: u64 = 1_024;
const RESPONSE_RECORD_LABEL: &str = "component-effect-response-v1";

/// Typed WIT effect response envelope for `molten.wasm.component.effects.v1`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum EffectResponse {
    KvValue(Option<alloc::vec::Vec<u8>>),
    Ack,
    DataspaceHandle(alloc::string::String),
    BlobBytes(alloc::vec::Vec<u8>),
    BlobStored {
        content_ref: alloc::string::String,
    },
    Denied {
        code: alloc::string::String,
        detail: alloc::string::String,
    },
}

impl EffectResponse {
    /// Encodes the response as a canonical packed Preserves value.
    pub fn to_packed(&self) -> molten_preserves_core::model::PackedValue {
        let (tag, payload) = match self {
            Self::KvValue(None) => ("kv-miss", alloc::vec::Vec::new()),
            Self::KvValue(Some(bytes)) => {
                ("kv-hit", alloc::vec![molten_preserves_core::model::PackedValue::ByteString(bytes.clone())])
            }
            Self::Ack => ("ack", alloc::vec::Vec::new()),
            Self::DataspaceHandle(handle) => {
                ("dataspace-handle", alloc::vec![molten_preserves_core::build::string(handle)])
            }
            Self::BlobBytes(bytes) => {
                ("blob-bytes", alloc::vec![molten_preserves_core::model::PackedValue::ByteString(bytes.clone())])
            }
            Self::BlobStored { content_ref } => {
                ("blob-stored", alloc::vec![molten_preserves_core::build::string(content_ref)])
            }
            Self::Denied { code, detail } => ("denied", alloc::vec![
                molten_preserves_core::build::string(code),
                molten_preserves_core::build::string(detail),
            ]),
        };
        debug_assert!(!tag.is_empty());
        debug_assert!(payload.len() <= 2);
        molten_preserves_core::build::record(RESPONSE_RECORD_LABEL, alloc::vec![
            molten_preserves_core::build::string(super::EFFECT_RESPONSE_SCHEMA),
            molten_preserves_core::build::string(tag),
            molten_preserves_core::build::sequence(payload),
        ])
    }

    /// Encodes the response into canonical packed Preserves wire bytes.
    pub fn encode_canonical(&self) -> alloc::vec::Vec<u8> {
        molten_preserves_core::writer::encode_canonical(&self.to_packed())
    }

    /// Computes the canonical `blake3:` content reference of this response.
    pub fn content_ref(&self) -> alloc::string::String {
        crate::refs::content_ref(&self.encode_canonical())
    }

    /// Decodes a canonical packed Preserves wire response subject to `max_bytes`.
    pub fn decode_canonical(bytes: &[u8], max_bytes: u64) -> Result<Self, super::EffectCodecError> {
        let value = decode_bounded(bytes, max_bytes)?;
        let fields = expect_record(&value, RESPONSE_RECORD_LABEL, 3)?;
        let schema = expect_string(&fields[0], "response.schema")?;
        if schema != super::EFFECT_RESPONSE_SCHEMA {
            return Err(super::EffectCodecError::InvalidEnvelope(alloc::format!(
                "unsupported response schema '{schema}'"
            )));
        }
        let tag = expect_string(&fields[1], "response.tag")?;
        let args = expect_sequence(&fields[2], "response.args")?;
        debug_assert_eq!(schema, super::EFFECT_RESPONSE_SCHEMA);
        debug_assert_eq!(fields.len(), 3);
        match tag {
            "kv-miss" => {
                expect_arity(args, 0, "kv-miss")?;
                Ok(Self::KvValue(None))
            }
            "kv-hit" => {
                expect_arity(args, 1, "kv-hit")?;
                Ok(Self::KvValue(Some(expect_bytes(&args[0], "kv-hit.bytes")?.to_vec())))
            }
            "ack" => {
                expect_arity(args, 0, "ack")?;
                Ok(Self::Ack)
            }
            "dataspace-handle" => {
                expect_arity(args, 1, "dataspace-handle")?;
                Ok(Self::DataspaceHandle(expect_string(&args[0], "dataspace-handle.handle")?.to_string()))
            }
            "blob-bytes" => {
                expect_arity(args, 1, "blob-bytes")?;
                Ok(Self::BlobBytes(expect_bytes(&args[0], "blob-bytes.bytes")?.to_vec()))
            }
            "blob-stored" => {
                expect_arity(args, 1, "blob-stored")?;
                Ok(Self::BlobStored {
                    content_ref: expect_string(&args[0], "blob-stored.content_ref")?.to_string(),
                })
            }
            "denied" => {
                expect_arity(args, 2, "denied")?;
                Ok(Self::Denied {
                    code: expect_string(&args[0], "denied.code")?.to_string(),
                    detail: expect_string(&args[1], "denied.detail")?.to_string(),
                })
            }
            other => Err(super::EffectCodecError::InvalidEnvelope(alloc::format!("unknown response tag '{other}'"))),
        }
    }
}

pub(super) fn decode_bounded(
    bytes: &[u8],
    max_bytes: u64,
) -> Result<molten_preserves_core::model::PackedValue, super::EffectCodecError> {
    let observed = super::usize_to_u64(bytes.len());
    if observed > max_bytes {
        return Err(super::EffectCodecError::PayloadTooLarge { observed, max_bytes });
    }
    let limits = molten_preserves_core::reader::DecodeLimits {
        max_bytes,
        max_depth: MAX_DECODE_DEPTH,
        max_nodes: MAX_DECODE_NODES,
        max_container_items: MAX_DECODE_ITEMS,
    };
    molten_preserves_core::reader::decode_canonical(bytes, &limits)
        .map_err(|e| super::EffectCodecError::DecodeFailed(alloc::format!("{e:?}")))
}

pub(super) fn expect_record<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    expected_label: &str,
    expected_arity: usize,
) -> Result<&'a [molten_preserves_core::model::PackedValue], super::EffectCodecError> {
    let molten_preserves_core::model::PackedValue::Record(rec) = value else {
        return Err(super::EffectCodecError::InvalidEnvelope("expected Preserves record".to_string()));
    };
    let molten_preserves_core::model::PackedValue::Symbol(label) = rec.label.as_ref() else {
        return Err(super::EffectCodecError::InvalidEnvelope("expected symbol record label".to_string()));
    };
    if label != expected_label {
        return Err(super::EffectCodecError::InvalidEnvelope(alloc::format!(
            "expected record label '{expected_label}', got '{label}'"
        )));
    }
    if rec.fields.len() != expected_arity {
        return Err(super::EffectCodecError::InvalidEnvelope(alloc::format!(
            "expected {expected_arity} fields for '{expected_label}', got {}",
            rec.fields.len()
        )));
    }
    debug_assert_eq!(label, expected_label);
    debug_assert_eq!(rec.fields.len(), expected_arity);
    Ok(&rec.fields)
}

pub(super) fn expect_sequence<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    field: &str,
) -> Result<&'a [molten_preserves_core::model::PackedValue], super::EffectCodecError> {
    type PackedValue = molten_preserves_core::model::PackedValue;
    match value {
        PackedValue::Sequence(items) => Ok(items),
        PackedValue::Boolean(_)
        | PackedValue::Double(_)
        | PackedValue::SignedInteger(_)
        | PackedValue::String(_)
        | PackedValue::ByteString(_)
        | PackedValue::Symbol(_)
        | PackedValue::Record(_)
        | PackedValue::Set(_)
        | PackedValue::Dictionary(_)
        | PackedValue::Embedded(_) => {
            Err(super::EffectCodecError::InvalidEnvelope(alloc::format!("expected sequence for {field}")))
        }
    }
}

pub(super) fn expect_string<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    field: &str,
) -> Result<&'a str, super::EffectCodecError> {
    type PackedValue = molten_preserves_core::model::PackedValue;
    match value {
        PackedValue::String(s) => Ok(s.as_str()),
        PackedValue::Boolean(_)
        | PackedValue::Double(_)
        | PackedValue::SignedInteger(_)
        | PackedValue::ByteString(_)
        | PackedValue::Symbol(_)
        | PackedValue::Record(_)
        | PackedValue::Sequence(_)
        | PackedValue::Set(_)
        | PackedValue::Dictionary(_)
        | PackedValue::Embedded(_) => {
            Err(super::EffectCodecError::InvalidEnvelope(alloc::format!("expected string for {field}")))
        }
    }
}

pub(super) fn expect_bytes<'a>(
    value: &'a molten_preserves_core::model::PackedValue,
    field: &str,
) -> Result<&'a [u8], super::EffectCodecError> {
    type PackedValue = molten_preserves_core::model::PackedValue;
    match value {
        PackedValue::ByteString(b) => Ok(b.as_slice()),
        PackedValue::Boolean(_)
        | PackedValue::Double(_)
        | PackedValue::SignedInteger(_)
        | PackedValue::String(_)
        | PackedValue::Symbol(_)
        | PackedValue::Record(_)
        | PackedValue::Sequence(_)
        | PackedValue::Set(_)
        | PackedValue::Dictionary(_)
        | PackedValue::Embedded(_) => {
            Err(super::EffectCodecError::InvalidEnvelope(alloc::format!("expected byte string for {field}")))
        }
    }
}

pub(super) fn expect_u64(
    value: &molten_preserves_core::model::PackedValue,
    field: &str,
) -> Result<u64, super::EffectCodecError> {
    type PackedValue = molten_preserves_core::model::PackedValue;
    match value {
        PackedValue::SignedInteger(n) => {
            let signed = n.to_i128().ok_or_else(|| {
                super::EffectCodecError::InvalidEnvelope(alloc::format!("integer overflow for {field}"))
            })?;
            let value = u64::try_from(signed).map_err(|_| {
                super::EffectCodecError::InvalidEnvelope(alloc::format!("expected non-negative u64 for {field}"))
            })?;
            debug_assert!(signed >= 0);
            debug_assert_eq!(i128::from(value), signed);
            Ok(value)
        }
        PackedValue::Boolean(_)
        | PackedValue::Double(_)
        | PackedValue::String(_)
        | PackedValue::ByteString(_)
        | PackedValue::Symbol(_)
        | PackedValue::Record(_)
        | PackedValue::Sequence(_)
        | PackedValue::Set(_)
        | PackedValue::Dictionary(_)
        | PackedValue::Embedded(_) => {
            Err(super::EffectCodecError::InvalidEnvelope(alloc::format!("expected integer for {field}")))
        }
    }
}

pub(super) fn expect_arity(
    args: &[molten_preserves_core::model::PackedValue],
    expected: usize,
    op: &str,
) -> Result<(), super::EffectCodecError> {
    if args.len() != expected {
        return Err(super::EffectCodecError::InvalidEnvelope(alloc::format!(
            "effect '{op}' expected {expected} args, got {}",
            args.len()
        )));
    }
    Ok(())
}
