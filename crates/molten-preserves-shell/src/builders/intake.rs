use crate::*;

pub fn strict_canonical_decode_with_ref(
    bytes: &[u8],
    expected_ref: &str,
    boundary: FieldLabel<'_>,
) -> Result<StrictCanonicalDecode> {
    let boundary_name = boundary.as_str();
    let expected = ContentRef::parse(expected_ref).map_err(|error| {
        Failure::invalid_harness(format!("{boundary_name} expected content ref is invalid: {error}"))
    })?;
    let decoded = strict_canonical_decode(bytes)?;
    if decoded.value_ref != expected {
        return Err(Failure::invalid_harness(format!(
            "{boundary_name} strict canonical decode ref mismatch: expected {}, got {}",
            expected, decoded.value_ref
        )));
    }
    Ok(decoded)
}

pub fn parse_canonical_bytes(bytes: &[u8]) -> Result<IoValue> {
    Ok(strict_canonical_decode(bytes)?.value)
}

pub fn canonical_hash(value: &IoValue) -> Result<String> {
    let bytes = canonical_bytes(value)?;
    Ok(content_ref_from_bytes(&bytes))
}

pub fn content_ref_from_bytes(bytes: &[u8]) -> String {
    molten_preserves_core::identity::ContentRef::of_bytes(bytes).into_string()
}

pub fn push_bounded<T>(
    values: &mut impl molten_preserves_core::bounded::VecSink<T>,
    value: T,
    maximum: impl molten_preserves_core::bounded::Count,
    label: &str,
) -> Result<()> {
    Ok(molten_preserves_core::bounded::push(values, value, maximum, label)?)
}

pub fn content_ref_from_blake3_hash(hash: blake3::Hash) -> String {
    molten_preserves_core::identity::ContentRef::from_hash(hash).into_string()
}

pub fn canonical_content_ref(value: &IoValue) -> Result<ContentRef> {
    ContentRef::parse(&canonical_hash(value)?)
}

// The `IOValue` parsers below keep their own traversal (see `molten_preserves_core::view` for why)
// and take every denial from the kernel's `ViewError`, so both share one set of messages; the
// `reader_parity` property holds their accept/deny decisions and results identical.
// r[impl molten.preserves_rail_toolkit.parser_builders]
// r[impl molten.preserves_rail_toolkit.negative_shapes]
pub fn simple_record_fields<'a>(
    value: &'a IoValue,
    label: &str,
    arity: u64,
) -> Result<std::borrow::Cow<'a, preserves::Record<Value<IoValue>>>> {
    let expected_arity = crate::bounded::usize_from_u64(arity, "record arity")?;
    value.collect_simple_record(label, Some(expected_arity)).ok_or_else(|| {
        Failure::from(ViewError::RecordShape {
            label: label.to_owned(),
            arity,
        })
    })
}

pub fn required_string_field(value: &Value<IoValue>, field: &str) -> Result<String> {
    value.as_string().map(|value| value.to_string()).ok_or_else(|| {
        Failure::from(ViewError::ExpectedString {
            field: field.to_owned(),
        })
    })
}

pub fn required_u64_field(value: &Value<IoValue>, field: &str) -> Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| Failure::invalid_harness(format!("expected u64 for {field}")))?
        .map_err(|error| Failure::invalid_harness(format!("u64 out of range for {field}: {error}")))
}
