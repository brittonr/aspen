//! Canonical packed Preserves wire codec built directly on `molten-preserves-core`.
//!
//! Guarantees byte-for-byte canonical encoding and BLAKE3 identity parity with the Aspen host.
// r[impl molten.wasm_component.official_aspen_sdk]

/// Default maximum single canonical Preserves payload size in bytes (256 KiB).
pub const DEFAULT_MAX_PAYLOAD_BYTES: u64 = 262_144;
/// Default bounded Preserves decode limits matching `molten.wasm.component.fabric.v1`.
pub const DEFAULT_DECODE_LIMITS: molten_preserves_core::reader::DecodeLimits =
    molten_preserves_core::reader::DecodeLimits {
        max_bytes: DEFAULT_MAX_PAYLOAD_BYTES,
        max_depth: 32,
        max_nodes: 4_096,
        max_container_items: 4_096,
    };

/// Typed error returned when decoding or validating canonical packed Preserves payloads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CodecError {
    Decode(molten_preserves_core::reader::failure::DecodeError),
    TypeMismatch { expected: &'static str },
    InvalidRecord { label: &'static str },
    InvalidRef(molten_preserves_core::identity::RefError),
    IntegerOutOfRange,
    PayloadTooLarge { byte_count: u64, max_bytes: u64 },
}

impl core::fmt::Display for CodecError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Decode(error) => write!(formatter, "non-canonical preserves bytes: {error}"),
            Self::TypeMismatch { expected } => write!(formatter, "preserves type mismatch: expected {expected}"),
            Self::InvalidRecord { label } => write!(formatter, "invalid preserves record shape for <{label}>"),
            Self::InvalidRef(error) => write!(formatter, "invalid preserves content ref: {error}"),
            Self::IntegerOutOfRange => formatter.write_str("preserves integer out of range for target type"),
            Self::PayloadTooLarge { byte_count, max_bytes } => {
                write!(formatter, "preserves payload of {byte_count} bytes exceeds ceiling of {max_bytes} bytes")
            }
        }
    }
}

impl core::error::Error for CodecError {}

impl From<molten_preserves_core::reader::failure::DecodeError> for CodecError {
    fn from(error: molten_preserves_core::reader::failure::DecodeError) -> Self {
        Self::Decode(error)
    }
}

impl From<molten_preserves_core::identity::RefError> for CodecError {
    fn from(error: molten_preserves_core::identity::RefError) -> Self {
        Self::InvalidRef(error)
    }
}

/// Encodes a `PackedValue` into canonical packed Preserves bytes identical to host encoding.
#[must_use]
pub fn encode_canonical_bytes(value: &molten_preserves_core::model::PackedValue) -> alloc::vec::Vec<u8> {
    molten_preserves_core::writer::encode_canonical(value)
}

/// Strictly decodes canonical packed Preserves bytes under bounded `DecodeLimits`.
///
/// # Errors
/// Returns [`CodecError`] if `bytes` are non-canonical, contain annotations/trailing bytes, or
/// exceed `limits`.
pub fn decode_canonical_bytes(
    bytes: &[u8],
    limits: &molten_preserves_core::reader::DecodeLimits,
) -> Result<molten_preserves_core::model::PackedValue, CodecError> {
    let Ok(byte_count) = u64::try_from(bytes.len()) else {
        return Err(CodecError::PayloadTooLarge {
            byte_count: limits.max_bytes.saturating_add(1),
            max_bytes: limits.max_bytes,
        });
    };
    if byte_count > limits.max_bytes {
        return Err(CodecError::PayloadTooLarge {
            byte_count,
            max_bytes: limits.max_bytes,
        });
    }
    molten_preserves_core::reader::decode_canonical(bytes, limits).map_err(CodecError::Decode)
}

/// Computes the canonical `blake3:<64 hex>` content reference of already-canonical bytes.
#[must_use]
pub fn canonical_content_ref(canonical_bytes: &[u8]) -> molten_preserves_core::identity::ContentRef {
    molten_preserves_core::identity::ContentRef::of_bytes(canonical_bytes)
}

/// Bidirectional canonical packed Preserves codec for guest messages, facts, and state values.
pub trait PreservesCodec: Sized {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue;

    /// # Errors
    /// Returns [`CodecError`] when `value` does not match the expected canonical schema.
    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, CodecError>;

    #[must_use]
    fn to_canonical_bytes(&self) -> alloc::vec::Vec<u8> {
        encode_canonical_bytes(&self.encode_preserves())
    }

    /// # Errors
    /// Returns [`CodecError`] if `bytes` are non-canonical or do not match the expected schema.
    fn from_canonical_bytes(bytes: &[u8]) -> Result<Self, CodecError> {
        Self::from_canonical_bytes_with_limits(bytes, &DEFAULT_DECODE_LIMITS)
    }

    /// # Errors
    /// Returns [`CodecError`] if `bytes` are non-canonical, exceed `limits`, or fail schema decode.
    fn from_canonical_bytes_with_limits(
        bytes: &[u8],
        limits: &molten_preserves_core::reader::DecodeLimits,
    ) -> Result<Self, CodecError> {
        let value = decode_canonical_bytes(bytes, limits)?;
        Self::decode_preserves(&value)
    }

    #[must_use]
    fn content_ref(&self) -> molten_preserves_core::identity::ContentRef {
        canonical_content_ref(&self.to_canonical_bytes())
    }
}

impl PreservesCodec for molten_preserves_core::model::PackedValue {
    fn encode_preserves(&self) -> Self {
        self.clone()
    }

    fn decode_preserves(value: &Self) -> Result<Self, CodecError> {
        Ok(value.clone())
    }
}

impl PreservesCodec for () {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::model::PackedValue::symbol_record("unit", alloc::vec::Vec::new())
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, CodecError> {
        value.symbol_record_fields("unit", 0).map(|_| ()).ok_or(CodecError::InvalidRecord { label: "unit" })
    }
}

impl PreservesCodec for bool {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::model::PackedValue::Boolean(*self)
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, CodecError> {
        match value {
            molten_preserves_core::model::PackedValue::Boolean(flag) => Ok(*flag),
            molten_preserves_core::model::PackedValue::Double(_)
            | molten_preserves_core::model::PackedValue::SignedInteger(_)
            | molten_preserves_core::model::PackedValue::String(_)
            | molten_preserves_core::model::PackedValue::ByteString(_)
            | molten_preserves_core::model::PackedValue::Symbol(_)
            | molten_preserves_core::model::PackedValue::Record(_)
            | molten_preserves_core::model::PackedValue::Sequence(_)
            | molten_preserves_core::model::PackedValue::Set(_)
            | molten_preserves_core::model::PackedValue::Dictionary(_)
            | molten_preserves_core::model::PackedValue::Embedded(_) => {
                Err(CodecError::TypeMismatch { expected: "boolean" })
            }
        }
    }
}

impl PreservesCodec for u64 {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::model::PackedValue::from(*self)
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, CodecError> {
        let molten_preserves_core::model::PackedValue::SignedInteger(integer) = value else {
            return Err(CodecError::TypeMismatch { expected: "u64" });
        };
        integer.to_u64().ok_or(CodecError::IntegerOutOfRange)
    }
}

impl PreservesCodec for u32 {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::model::PackedValue::from(u64::from(*self))
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, CodecError> {
        let wide = u64::decode_preserves(value)?;
        Self::try_from(wide).map_err(|_| CodecError::IntegerOutOfRange)
    }
}

impl PreservesCodec for i64 {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::model::PackedValue::from(*self)
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, CodecError> {
        let molten_preserves_core::model::PackedValue::SignedInteger(integer) = value else {
            return Err(CodecError::TypeMismatch { expected: "i64" });
        };
        integer.to_i128().and_then(|val| Self::try_from(val).ok()).ok_or(CodecError::IntegerOutOfRange)
    }
}

impl PreservesCodec for alloc::string::String {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::model::PackedValue::String(self.clone())
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, CodecError> {
        value.as_str().map(Self::from).ok_or(CodecError::TypeMismatch { expected: "string" })
    }
}

impl PreservesCodec for alloc::vec::Vec<u8> {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::model::PackedValue::ByteString(self.clone())
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, CodecError> {
        match value {
            molten_preserves_core::model::PackedValue::ByteString(bytes) => Ok(bytes.clone()),
            molten_preserves_core::model::PackedValue::Boolean(_)
            | molten_preserves_core::model::PackedValue::Double(_)
            | molten_preserves_core::model::PackedValue::SignedInteger(_)
            | molten_preserves_core::model::PackedValue::String(_)
            | molten_preserves_core::model::PackedValue::Symbol(_)
            | molten_preserves_core::model::PackedValue::Record(_)
            | molten_preserves_core::model::PackedValue::Sequence(_)
            | molten_preserves_core::model::PackedValue::Set(_)
            | molten_preserves_core::model::PackedValue::Dictionary(_)
            | molten_preserves_core::model::PackedValue::Embedded(_) => Err(CodecError::TypeMismatch {
                expected: "byte-string",
            }),
        }
    }
}

impl PreservesCodec for molten_preserves_core::identity::ContentRef {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::model::PackedValue::string(self.as_str())
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, CodecError> {
        let text = value.as_str().ok_or(CodecError::TypeMismatch {
            expected: "content-ref string",
        })?;
        Self::parse(text).map_err(CodecError::InvalidRef)
    }
}

impl<T: PreservesCodec> PreservesCodec for Option<T> {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        match self {
            None => molten_preserves_core::model::PackedValue::symbol_record("none", alloc::vec::Vec::new()),
            Some(inner) => {
                molten_preserves_core::model::PackedValue::symbol_record("some", alloc::vec![inner.encode_preserves()])
            }
        }
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, CodecError> {
        if value.symbol_record_fields("none", 0).is_some() {
            return Ok(None);
        }
        let Some([inner]) = value.symbol_record_fields("some", 1) else {
            return Err(CodecError::InvalidRecord { label: "some|none" });
        };
        T::decode_preserves(inner).map(Some)
    }
}

impl<T: PreservesCodec> PreservesCodec for alloc::vec::Vec<T> {
    fn encode_preserves(&self) -> molten_preserves_core::model::PackedValue {
        let mut items = alloc::vec::Vec::with_capacity(self.len());
        for entry in self {
            items.push(entry.encode_preserves());
        }
        molten_preserves_core::model::PackedValue::Sequence(items)
    }

    fn decode_preserves(value: &molten_preserves_core::model::PackedValue) -> Result<Self, CodecError> {
        let molten_preserves_core::model::PackedValue::Sequence(items) = value else {
            return Err(CodecError::TypeMismatch { expected: "sequence" });
        };
        let mut decoded = alloc::vec::Vec::with_capacity(items.len());
        for item in items {
            decoded.push(T::decode_preserves(item)?);
        }
        Ok(decoded)
    }
}
