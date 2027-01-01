//! Canonical packed Preserves wire codec built directly on `molten-preserves-core`.
//!
//! Guarantees byte-for-byte canonical encoding and BLAKE3 identity parity with the Aspen host.
// r[impl molten.wasm_component.official_aspen_sdk]

mod impls;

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
#[octet::sealed_enum]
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
    fn to_canonical_bytes(&self) -> alloc::vec::Vec<u8>;

    /// # Errors
    /// Returns [`CodecError`] if `bytes` are non-canonical or do not match the expected schema.
    fn from_canonical_bytes(bytes: &[u8]) -> Result<Self, CodecError>;

    /// # Errors
    /// Returns [`CodecError`] if `bytes` are non-canonical, exceed `limits`, or fail schema decode.
    fn from_canonical_bytes_with_limits(
        bytes: &[u8],
        limits: &molten_preserves_core::reader::DecodeLimits,
    ) -> Result<Self, CodecError>;

    #[must_use]
    fn content_ref(&self) -> molten_preserves_core::identity::ContentRef;
}
