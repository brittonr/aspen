use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ContentRefErrorStyle {
    ExpectedForField,
    UnsupportedField,
    MustBeCanonicalBlake3,
    MustBeCanonicalWithValue,
    InvalidNamedRef,
}

pub fn validate_content_ref_styled(reference: &str, field: FieldLabel<'_>, style: ContentRefErrorStyle) -> Result<()> {
    validate_content_ref_styled_with(reference, field, style, validate_content_ref)
}

pub fn validate_content_ref_styled_with(
    reference: &str,
    field: FieldLabel<'_>,
    style: ContentRefErrorStyle,
    validate: fn(&str) -> Result<()>,
) -> Result<()> {
    if matches!(style, ContentRefErrorStyle::MustBeCanonicalBlake3 | ContentRefErrorStyle::MustBeCanonicalWithValue) {
        validate_non_empty(reference, field)?;
    }
    let field_name = field.as_str();
    validate(reference).map_err(|error| {
        let message = match style {
            ContentRefErrorStyle::ExpectedForField => {
                format!("expected canonical content ref for {field_name}, got {reference}: {error}")
            }
            ContentRefErrorStyle::UnsupportedField => {
                format!("unsupported {field_name} {reference}; expected canonical content ref: {error}")
            }
            ContentRefErrorStyle::MustBeCanonicalBlake3 => {
                format!("{field_name} must be a canonical blake3 content ref: {error}")
            }
            ContentRefErrorStyle::MustBeCanonicalWithValue => {
                format!("{field_name} must be a canonical content ref, got {reference}: {error}")
            }
            ContentRefErrorStyle::InvalidNamedRef => {
                format!("invalid {field_name} ref {reference}: {error}")
            }
        };
        Failure::invalid_harness(message)
    })?;
    debug_assert!(!field_name.is_empty());
    debug_assert!(
        !matches!(style, ContentRefErrorStyle::MustBeCanonicalBlake3 | ContentRefErrorStyle::MustBeCanonicalWithValue)
            || !reference.is_empty()
    );
    Ok(())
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
        validate_content_ref_styled(&reference, FieldLabel(field), style)?;
        Ok(reference)
    })
}
