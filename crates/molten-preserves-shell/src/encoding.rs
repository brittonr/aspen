use super::*;

mod digest;
mod envelope;
mod formats;

pub use self::digest::*;
pub use self::envelope::*;
pub use self::formats::*;

pub fn parse_text(source: &str) -> Result<IoValue> {
    preserves::read_iovalue_text(source, false).map_err(|error| Failure::Preserves(error.to_string()))
}

pub fn to_text(value: &IoValue) -> Result<String> {
    preserves::write_iovalue_text(value, false).map_err(|error| Failure::Preserves(error.to_string()))
}

/// Canonical packed bytes of `value`, without annotations, from the kernel's borrowed encoder.
pub fn canonical_bytes(value: &IoValue) -> Result<Vec<u8>> {
    crate::bridge::encode::write_iovalue(value)
}

/// The kernel `PackedValue` of `value`, for shells that hand a value to a `no_std` kernel.
/// Annotations are dropped, as they are for canonical bytes.
pub fn packed_from_iovalue(value: &IoValue) -> Result<molten_preserves_core::model::PackedValue> {
    crate::bridge::values::packed_from_iovalue(value)
}

/// The `IOValue` of a kernel `PackedValue`, for shells that hand a kernel result to `IOValue`
/// callers.
pub fn iovalue_from_packed(value: &molten_preserves_core::model::PackedValue) -> Result<IoValue> {
    crate::bridge::values::iovalue_from_packed(value)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrictCanonicalDecode {
    pub value: IoValue,
    pub canonical_bytes: Vec<u8>,
    pub value_ref: ContentRef,
}

// r[impl molten.preserves_canonical_bytes.strict_decode]
// r[impl molten.preserves_canonical_bytes.noncanonical_denial]
pub fn strict_canonical_decode(bytes: &[u8]) -> Result<StrictCanonicalDecode> {
    let limits = molten_preserves_core::reader::DecodeLimits::IN_MEMORY;
    let packed = molten_preserves_core::reader::decode_canonical(bytes, &limits).map_err(strict_decode_failure)?;
    Ok(StrictCanonicalDecode {
        value: crate::bridge::values::iovalue_from_packed(&packed)?,
        canonical_bytes: bytes.to_vec(),
        value_ref: ContentRef::from(molten_preserves_core::identity::ContentRef::of_bytes(bytes)),
    })
}

/// Keeps the established failure classes through the kernel's shared `StrictDecodeError`: bytes no
/// Preserves reader accepts are `Preserves` errors; parseable bytes that are not the canonical
/// encoding of their value, or exceed a limit, are denials.
pub(super) fn strict_decode_failure(error: molten_preserves_core::reader::failure::DecodeError) -> Failure {
    Failure::from_kernel(molten_preserves_core::reader::failure::StrictDecodeError(error))
}
