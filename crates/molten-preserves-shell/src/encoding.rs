use super::*;
pub const HASH_ALGORITHM: &str = molten_preserves_core::identity::HASH_ALGORITHM;

// r[impl molten.runtime_spine.canonical_content_refs.shape]
// r[impl molten.runtime_spine.canonical_content_refs.negative_tests]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ContentRef(pub(super) String);

impl ContentRef {
    pub fn parse(value: impl AsRef<str>) -> Result<Self> {
        let value = value.as_ref();
        validate_content_ref(value)?;
        Ok(Self(value.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

impl AsRef<str> for ContentRef {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl std::fmt::Display for ContentRef {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl std::str::FromStr for ContentRef {
    type Err = MoltenError;

    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl TryFrom<&str> for ContentRef {
    type Error = MoltenError;

    fn try_from(value: &str) -> std::result::Result<Self, Self::Error> {
        Self::parse(value)
    }
}

impl TryFrom<String> for ContentRef {
    type Error = MoltenError;

    fn try_from(value: String) -> std::result::Result<Self, Self::Error> {
        Self::parse(value)
    }
}

impl From<molten_preserves_core::identity::ContentRef> for ContentRef {
    fn from(reference: molten_preserves_core::identity::ContentRef) -> Self {
        Self(reference.into_string())
    }
}

impl serde::Serialize for ContentRef {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where S: serde::Serializer {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> serde::Deserialize<'de> for ContentRef {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where D: serde::Deserializer<'de> {
        let value = <String as serde::Deserialize>::deserialize(deserializer)?;
        Self::parse(value).map_err(serde::de::Error::custom)
    }
}

// r[impl molten.runtime_spine.no_std_preserves_packed_kernel]
pub fn validate_content_ref(value: &str) -> Result<()> {
    molten_preserves_core::identity::validate_ref(value).map_err(|error| crate::bridge::refs::ref_failure(value, error))
}

pub fn content_ref_has_prefix(value: &str) -> bool {
    molten_preserves_core::identity::has_ref_prefix(value)
}

pub fn content_ref_hex(value: &str) -> Result<&str> {
    molten_preserves_core::identity::ref_digest(value).map_err(|error| crate::bridge::refs::ref_failure(value, error))
}

// r[impl molten.runtime_spine.canonical_content_refs.filename_readback]
pub fn content_ref_from_hex(hex: &str) -> Result<String> {
    let reference = format!("{}{hex}", molten_preserves_core::identity::BLAKE3_REF_PREFIX);
    molten_preserves_core::identity::ContentRef::from_hex(hex)
        .map(molten_preserves_core::identity::ContentRef::into_string)
        .map_err(|error| crate::bridge::refs::ref_failure(&reference, error))
}

pub fn parse_text(source: &str) -> Result<IoValue> {
    preserves::read_iovalue_text(source, false).map_err(|error| MoltenError::Preserves(error.to_string()))
}

pub fn to_text(value: &IoValue) -> Result<String> {
    preserves::write_iovalue_text(value, false).map_err(|error| MoltenError::Preserves(error.to_string()))
}

/// Canonical packed bytes of `value`, without annotations, from the kernel's borrowed encoder.
pub fn canonical_bytes(value: &IoValue) -> Result<Vec<u8>> {
    crate::bridge::encode::encode_iovalue(value)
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
pub(super) fn strict_decode_failure(error: molten_preserves_core::reader::failure::DecodeError) -> MoltenError {
    MoltenError::from_kernel(molten_preserves_core::reader::failure::StrictDecodeError(error))
}

fn hash_length_prefixed(
    hasher: &mut blake3::Hasher,
    bytes: &[u8],
    encode_length: fn(u64) -> [u8; 8],
    label: &str,
) -> Result<()> {
    let length =
        u64::try_from(bytes.len()).map_err(|_| MoltenError::invalid_harness(format!("{label} exceeds u64")))?;
    hasher.update(&encode_length(length));
    hasher.update(bytes);
    Ok(())
}

pub fn hash_length_prefixed_be_bytes(hasher: &mut blake3::Hasher, bytes: &[u8], label: &str) -> Result<()> {
    hash_length_prefixed(hasher, bytes, u64::to_be_bytes, label)
}

pub fn hash_length_prefixed_be_str(hasher: &mut blake3::Hasher, value: &str, label: &str) -> Result<()> {
    hash_length_prefixed(hasher, value.as_bytes(), u64::to_be_bytes, label)
}

pub fn hash_length_prefixed_le_str(hasher: &mut blake3::Hasher, value: &str, label: &str) -> Result<()> {
    hash_length_prefixed(hasher, value.as_bytes(), u64::to_le_bytes, label)
}

/// Canonical packed Preserves record envelope carrying its derived `blake3:` ref,
/// canonical `IOValue`, and packed bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalPreservesRecord {
    pub record_ref: String,
    pub value: IoValue,
    pub bytes: Vec<u8>,
}

/// Encodes `value` into canonical packed Preserves bytes and derives its unkeyed `blake3:` ref.
pub fn canonical_preserves_record(value: IoValue) -> Result<CanonicalPreservesRecord> {
    let bytes = canonical_bytes(&value)?;
    Ok(CanonicalPreservesRecord {
        record_ref: content_ref_from_bytes(&bytes),
        value,
        bytes,
    })
}

/// Encodes `value` into canonical packed Preserves bytes and derives a domain-separated `blake3:`
/// ref using `blake3::Hasher::new_derive_key(context)` over length-prefixed big-endian `kind` and
/// canonical `bytes`.
pub fn keyed_canonical_preserves_record(context: &str, kind: &str, value: IoValue) -> Result<CanonicalPreservesRecord> {
    bounded_keyed_canonical_preserves_record(context, kind, value, None)
}

/// Like [`keyed_canonical_preserves_record`], additionally denying packed records whose byte
/// length exceeds `max_bytes` before hashing.
pub fn bounded_keyed_canonical_preserves_record(
    context: &str,
    kind: &str,
    value: IoValue,
    max_bytes: Option<usize>,
) -> Result<CanonicalPreservesRecord> {
    let bytes = canonical_bytes(&value)?;
    if let Some(limit) = max_bytes
        && bytes.len() > limit
    {
        return Err(MoltenError::invalid_harness(format!(
            "canonical {kind} record exceeds its canonical byte bound ({} > {limit})",
            bytes.len()
        )));
    }
    let mut hasher = blake3::Hasher::new_derive_key(context);
    hash_length_prefixed_be_str(&mut hasher, kind, "canonical record kind")?;
    hash_length_prefixed_be_bytes(&mut hasher, &bytes, "canonical record bytes")?;
    Ok(CanonicalPreservesRecord {
        record_ref: content_ref_from_blake3_hash(hasher.finalize()),
        value,
        bytes,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContentRefErrorStyle {
    ExpectedForField,
    UnsupportedField,
    MustBeCanonicalBlake3,
    MustBeCanonicalWithValue,
    InvalidNamedRef,
}

pub fn validate_content_ref_styled(reference: &str, field: &str, style: ContentRefErrorStyle) -> Result<()> {
    validate_content_ref_styled_with(reference, field, style, validate_content_ref)
}

pub fn validate_content_ref_styled_with(
    reference: &str,
    field: &str,
    style: ContentRefErrorStyle,
    validate: fn(&str) -> Result<()>,
) -> Result<()> {
    if matches!(style, ContentRefErrorStyle::MustBeCanonicalBlake3 | ContentRefErrorStyle::MustBeCanonicalWithValue) {
        validate_non_empty(reference, field)?;
    }
    validate(reference).map_err(|error| {
        let message = match style {
            ContentRefErrorStyle::ExpectedForField => {
                format!("expected canonical content ref for {field}, got {reference}: {error}")
            }
            ContentRefErrorStyle::UnsupportedField => {
                format!("unsupported {field} {reference}; expected canonical content ref: {error}")
            }
            ContentRefErrorStyle::MustBeCanonicalBlake3 => {
                format!("{field} must be a canonical blake3 content ref: {error}")
            }
            ContentRefErrorStyle::MustBeCanonicalWithValue => {
                format!("{field} must be a canonical content ref, got {reference}: {error}")
            }
            ContentRefErrorStyle::InvalidNamedRef => {
                format!("invalid {field} ref {reference}: {error}")
            }
        };
        MoltenError::invalid_harness(message)
    })
}

/// Decodes an optional Preserves field encoded as `<none>`, `<some value>`, or a bare `value`,
/// delegating the inner element to `parse_some`.
///
/// Prefer [`optional_content_ref`] / [`optional_content_ref_string`] for strict canonical
/// boundaries that reject bare strings.
pub fn parse_optional_record_value<T>(
    value: &Value<IoValue>,
    parse_some: impl FnOnce(&Value<IoValue>) -> Result<T>,
) -> Result<Option<T>> {
    if value.collect_simple_record(molten_preserves_core::identity::NONE_LABEL, Some(0)).is_some() {
        return Ok(None);
    }
    if let Some(fields) = value.collect_simple_record(molten_preserves_core::identity::SOME_LABEL, Some(1)) {
        return parse_some(&fields[0]).map(Some);
    }
    parse_some(value).map(Some)
}

pub fn parse_optional_string_value(value: &Value<IoValue>, field: &str) -> Result<Option<String>> {
    parse_optional_record_value(value, |item| required_string_field(item, field))
}

pub fn parse_optional_ref_styled(
    value: &Value<IoValue>,
    field: &str,
    style: ContentRefErrorStyle,
) -> Result<Option<String>> {
    parse_optional_record_value(value, |item| {
        let reference = required_string_field(item, field)?;
        validate_content_ref_styled(&reference, field, style)?;
        Ok(reference)
    })
}
