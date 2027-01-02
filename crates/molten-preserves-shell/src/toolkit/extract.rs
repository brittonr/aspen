use crate::*;

pub fn optional_content_ref_string(value: &Value<IoValue>, field: &str) -> Result<Option<String>> {
    Ok(optional_content_ref(value, field)?.map(ContentRef::into_string))
}

pub fn required_sequence_field<'a>(
    value: &'a Value<IoValue>,
    field: &str,
) -> Result<std::borrow::Cow<'a, Vec<Value<IoValue>>>> {
    value.collect_sequence().ok_or_else(|| {
        Failure::from(ViewError::ExpectedSequence {
            field: field.to_owned(),
        })
    })
}

pub fn record_string_field(value: &Value<IoValue>, spec: RecordField<'_>) -> Result<String> {
    let value = value_to_iovalue(value);
    let record = simple_record_fields(&value, spec.record, 1)?;
    required_string_field(&record[0], spec.field)
}

pub fn record_content_ref(value: &Value<IoValue>, spec: RecordField<'_>) -> Result<ContentRef> {
    let value = value_to_iovalue(value);
    let record = simple_record_fields(&value, spec.record, 1)?;
    required_content_ref(&record[0], spec.field)
}

pub fn record_content_ref_string(value: &Value<IoValue>, spec: RecordField<'_>) -> Result<String> {
    Ok(record_content_ref(value, spec)?.into_string())
}

pub fn record_content_ref_sequence(
    value: &Value<IoValue>,
    spec: RecordField<'_>,
    maximum: u64,
) -> Result<Vec<ContentRef>> {
    let maximum = crate::bounded::usize_from_u64(maximum, spec.field)?;
    let value = value_to_iovalue(value);
    let record = simple_record_fields(&value, spec.record, 1)?;
    let values = required_sequence_field(&record[0], spec.field)?;
    crate::bounded::ensure_count_at_most(
        crate::bounded::CountLimit {
            count: values.len(),
            maximum,
        },
        spec.field,
    )?;
    let mut refs = Vec::with_capacity(values.len());
    for item in values.iter() {
        refs.push(required_content_ref(item, spec.field)?);
    }
    Ok(refs)
}

pub fn record_content_ref_strings(value: &Value<IoValue>, spec: RecordField<'_>, maximum: u64) -> Result<Vec<String>> {
    Ok(record_content_ref_sequence(value, spec, maximum)?
        .into_iter()
        .map(ContentRef::into_string)
        .collect())
}

pub fn optional_value(value: Option<IoValue>) -> IoValue {
    let none = molten_preserves_core::identity::NONE_LABEL;
    let some = molten_preserves_core::identity::SOME_LABEL;
    value.map_or_else(|| record(none, Vec::new()), |value| record(some, vec![value]))
}

pub fn optional_string_value(value: Option<&str>) -> IoValue {
    optional_value(value.map(string))
}

pub fn optional_u64_value(value: Option<u64>) -> IoValue {
    optional_value(value.map(u64_value))
}

pub fn optional_ref_value(value: Option<&str>) -> IoValue {
    optional_string_value(value)
}

pub fn refs_sequence(refs: &[String]) -> IoValue {
    sequence(refs.iter().map(string).collect())
}
