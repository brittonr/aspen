use crate::*;

pub fn validate_stable_id(value: &str, label: FieldLabel<'_>) -> Result<()> {
    Ok(molten_preserves_core::view::validate_stable_id(value, label)?)
}

#[octet::sealed_enum]
enum SchemaMismatchStyle {
    Unsupported,
    Expected,
    Mismatch,
}

fn check_schema_field(
    value: &Value<IoValue>,
    expected: &str,
    field: FieldLabel<'_>,
    style: SchemaMismatchStyle,
) -> Result<()> {
    let field_name = field.as_str();
    let actual = required_string_field(value, field_name)?;
    if actual == expected {
        return Ok(());
    }
    let message = match style {
        SchemaMismatchStyle::Unsupported => format!("unsupported {field_name} schema {actual}; expected {expected}"),
        SchemaMismatchStyle::Expected => format!("expected {field_name} {expected}, got {actual}"),
        SchemaMismatchStyle::Mismatch => format!("{field_name} schema mismatch: got {actual}, expected {expected}"),
    };
    Err(Failure::invalid_harness(message))
}

pub fn require_schema_field(value: &Value<IoValue>, expected: &str, context: FieldLabel<'_>) -> Result<()> {
    check_schema_field(value, expected, context, SchemaMismatchStyle::Unsupported)
}

pub fn require_expected_schema(value: &Value<IoValue>, expected: &str, field: FieldLabel<'_>) -> Result<()> {
    check_schema_field(value, expected, field, SchemaMismatchStyle::Expected)
}

pub fn require_schema_mismatch(value: &Value<IoValue>, expected: &str, label: FieldLabel<'_>) -> Result<()> {
    check_schema_field(value, expected, label, SchemaMismatchStyle::Mismatch)
}

#[octet::sealed_enum]
enum BlanknessCheck {
    NonEmpty,
    NonBlank,
}

fn check_text_presence(value: &str, field: FieldLabel<'_>, mode: BlanknessCheck) -> Result<()> {
    let (missing, message) = match mode {
        BlanknessCheck::NonEmpty => (value.is_empty(), "cannot be empty"),
        BlanknessCheck::NonBlank => (value.trim().is_empty(), "must not be empty"),
    };
    if missing {
        Err(Failure::invalid_harness(format!("{} {message}", field.as_str())))
    } else {
        Ok(())
    }
}

pub fn validate_non_empty(value: &str, field: FieldLabel<'_>) -> Result<()> {
    check_text_presence(value, field, BlanknessCheck::NonEmpty)
}

pub fn validate_non_blank(value: &str, field: FieldLabel<'_>) -> Result<()> {
    check_text_presence(value, field, BlanknessCheck::NonBlank)
}

pub fn validate_vocabulary(value: &str, allowed: &[&str], label: FieldLabel<'_>) -> Result<()> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!("unsupported {} {value}", label.as_str())))
    }
}

pub fn require_allowed_value(value: &str, allowed: &[&str], label: FieldLabel<'_>) -> Result<()> {
    validate_vocabulary(value, allowed, label).map_err(|_| {
        let expected = format_allowed_vocabulary(allowed);
        Failure::invalid_harness(format!("unsupported {} {value}; expected {expected}", label.as_str()))
    })
}

fn format_allowed_vocabulary(allowed: &[&str]) -> String {
    match allowed {
        [] => String::new(),
        [single] => (*single).to_string(),
        [first, second] => format!("{first} or {second}"),
        [prefix @ .., last] => format!("{}, or {last}", prefix.join(", ")),
    }
}

pub fn required_content_ref(value: &Value<IoValue>, field: &str) -> Result<ContentRef> {
    let reference = required_string_field(value, field)?;
    match molten_preserves_core::identity::validate_ref(&reference) {
        Ok(()) => Ok(ContentRef(reference)),
        Err(error) => Err(Failure::from(ViewError::ContentRef {
            field: field.to_owned(),
            value: reference,
            error,
        })),
    }
}

pub fn required_content_ref_string(value: &Value<IoValue>, field: &str) -> Result<String> {
    Ok(required_content_ref(value, field)?.into_string())
}

/// Decodes the single canonical `Option<ContentRef>` encoding: `<none>` or `<some "blake3:...">`. A
/// bare string is a second encoding of `Some` and is rejected so one logical value has one
/// canonical identity.
// r[impl molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
pub fn optional_content_ref(value: &Value<IoValue>, field: &str) -> Result<Option<ContentRef>> {
    crate::bridge::refs::decode_optional_ref(&value_to_iovalue(value)).map_err(|issue| {
        let field = field.to_owned();
        match issue {
            crate::bridge::refs::OptionalRefIssue::Shape => Failure::from(ViewError::OptionalRefShape { field }),
            crate::bridge::refs::OptionalRefIssue::NotString => Failure::from(ViewError::ExpectedString { field }),
            crate::bridge::refs::OptionalRefIssue::InvalidRef { value, error } => {
                Failure::from(ViewError::ContentRef { field, value, error })
            }
            crate::bridge::refs::OptionalRefIssue::Conversion(error) => error,
        }
    })
}
