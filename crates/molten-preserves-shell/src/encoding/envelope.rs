use super::*;

fn hash_length_prefixed(
    hasher: &mut blake3::Hasher,
    bytes: &[u8],
    encode_length: fn(u64) -> [u8; 8],
    label: &str,
) -> Result<()> {
    let length_bytes =
        u64::try_from(bytes.len()).map_err(|_| Failure::invalid_harness(format!("{label} exceeds u64")))?;
    hasher.update(&encode_length(length_bytes));
    hasher.update(bytes);
    Ok(())
}

pub fn hash_length_prefixed_be_bytes(hasher: &mut blake3::Hasher, bytes: &[u8], label: &str) -> Result<()> {
    hash_length_prefixed(hasher, bytes, u64::to_be_bytes, label)
}

/// Domain separation `(context, kind)` scope for deriving a keyed canonical record reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyedRecordScope<'a> {
    pub context: &'a str,
    pub kind: &'a str,
}

pub fn hash_length_prefixed_be_str(hasher: &mut blake3::Hasher, value: &str, label: FieldLabel<'_>) -> Result<()> {
    hash_length_prefixed(hasher, value.as_bytes(), u64::to_be_bytes, label.as_str())
}

pub fn hash_length_prefixed_le_str(hasher: &mut blake3::Hasher, value: &str, label: FieldLabel<'_>) -> Result<()> {
    hash_length_prefixed(hasher, value.as_bytes(), u64::to_le_bytes, label.as_str())
}

/// Canonical packed Preserves record envelope carrying its derived `blake3:` ref,
/// canonical `IOValue`, and packed bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalRecord {
    pub record_ref: String,
    pub value: IoValue,
    pub bytes: Vec<u8>,
}

/// Encodes `value` into canonical packed Preserves bytes and derives its unkeyed `blake3:` ref.
pub fn canonical_record(value: IoValue) -> Result<CanonicalRecord> {
    let bytes = canonical_bytes(&value)?;
    Ok(CanonicalRecord {
        record_ref: content_ref_from_bytes(&bytes),
        value,
        bytes,
    })
}

/// Encodes `value` into canonical packed Preserves bytes and derives a domain-separated `blake3:`
/// ref using `blake3::Hasher::new_derive_key(scope.context)` over length-prefixed big-endian
/// `scope.kind` and canonical `bytes`.
pub fn keyed_canonical_record(scope: KeyedRecordScope<'_>, value: IoValue) -> Result<CanonicalRecord> {
    bounded_keyed_canonical_record(scope, value, None)
}

/// Like [`keyed_canonical_record`], additionally denying packed records whose byte
/// length exceeds `max_bytes` before hashing.
pub fn bounded_keyed_canonical_record(
    scope: KeyedRecordScope<'_>,
    value: IoValue,
    max_bytes: Option<u64>,
) -> Result<CanonicalRecord> {
    let bytes = canonical_bytes(&value)?;
    if let Some(bound_bytes) = max_bytes
        && !u64::try_from(bytes.len()).is_ok_and(|len| len <= bound_bytes)
    {
        return Err(Failure::invalid_harness(format!(
            "canonical {} record exceeds its canonical byte bound ({} > {bound_bytes})",
            scope.kind,
            bytes.len()
        )));
    }
    let mut hasher = blake3::Hasher::new_derive_key(scope.context);
    hash_length_prefixed_be_str(&mut hasher, scope.kind, FieldLabel("canonical record kind"))?;
    hash_length_prefixed_be_bytes(&mut hasher, &bytes, "canonical record bytes")?;
    let record_ref = content_ref_from_blake3_hash(hasher.finalize());
    debug_assert!(max_bytes.is_none_or(|bound| u64::try_from(bytes.len()).is_ok_and(|len| len <= bound)));
    debug_assert!(!record_ref.is_empty());
    Ok(CanonicalRecord {
        record_ref,
        value,
        bytes,
    })
}
