//! Field readers over `PackedValue` records, mirroring the rail's `IOValue` parsers.

use alloc::borrow::ToOwned;

use crate::bounded::Count;

type String = alloc::string::String;
type Vec<T> = alloc::vec::Vec<T>;
type ViewError = super::ViewError;
type ContentRef = crate::identity::ContentRef;
type PackedValue = crate::model::PackedValue;

/// The fields of `<label ...>` with exactly `arity` fields.
// r[impl molten.preserves_rail_toolkit.parser_builders]
// r[impl molten.preserves_rail_toolkit.negative_shapes]
pub fn simple_record_fields<'a>(
    value: &'a PackedValue,
    label: &str,
    arity: u64,
) -> Result<&'a [PackedValue], ViewError> {
    arity.to_usize("record arity")?;
    value.symbol_record_fields(label, arity).ok_or_else(|| ViewError::RecordShape {
        label: label.to_owned(),
        arity,
    })
}

pub fn required_string_field(value: &PackedValue, field: &str) -> Result<String, ViewError> {
    required_str(value, field).map(str::to_owned)
}

pub fn required_content_ref(value: &PackedValue, field: &str) -> Result<ContentRef, ViewError> {
    parse_ref(required_str(value, field)?, super::FieldLabel(field))
}

pub fn required_content_ref_string(value: &PackedValue, field: &str) -> Result<String, ViewError> {
    Ok(required_content_ref(value, field)?.into_string())
}

/// Decodes the single canonical `Option<ContentRef>` encoding: `<none>` or `<some "blake3:...">`.
/// A bare string is a second encoding of `Some` and is rejected.
// r[impl molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
pub fn optional_content_ref(value: &PackedValue, field: &str) -> Result<Option<ContentRef>, ViewError> {
    crate::identity::decode_optional_ref(value).map_err(|error| match error {
        crate::identity::OptionalRefError::Shape => ViewError::OptionalRefShape {
            field: field.to_owned(),
        },
        crate::identity::OptionalRefError::NotString => ViewError::ExpectedString {
            field: field.to_owned(),
        },
        crate::identity::OptionalRefError::InvalidRef(error) => ViewError::ContentRef {
            field: field.to_owned(),
            value: some_text(value).to_owned(),
            error,
        },
    })
}

pub fn optional_content_ref_string(value: &PackedValue, field: &str) -> Result<Option<String>, ViewError> {
    Ok(optional_content_ref(value, field)?.map(ContentRef::into_string))
}

pub fn required_sequence_field<'a>(value: &'a PackedValue, field: &str) -> Result<&'a [PackedValue], ViewError> {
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
        | PackedValue::Embedded(_) => Err(ViewError::ExpectedSequence {
            field: field.to_owned(),
        }),
    }
}

/// Expected wrapper record label paired with the diagnostic field name of its inner value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordField<'a> {
    pub record: &'a str,
    pub field: &'a str,
}

impl<'a> RecordField<'a> {
    pub const fn same(label: &'a str) -> Self {
        Self {
            record: label,
            field: label,
        }
    }
}

/// The string in `<record_name "...">`.
pub fn record_string_field(value: &PackedValue, spec: RecordField<'_>) -> Result<String, ViewError> {
    required_string_field(single_record_field(value, spec.record)?, spec.field)
}

mod pointers {
    use alloc::borrow::ToOwned;

    use crate::bounded::Count;

    /// The content reference in `<record_name "blake3:...">`.
    pub fn record_content_ref(
        value: &super::PackedValue,
        spec: super::RecordField<'_>,
    ) -> Result<super::ContentRef, super::ViewError> {
        super::required_content_ref(super::single_record_field(value, spec.record)?, spec.field)
    }

    pub fn record_content_ref_string(
        value: &super::PackedValue,
        spec: super::RecordField<'_>,
    ) -> Result<super::String, super::ViewError> {
        Ok(record_content_ref(value, spec)?.into_string())
    }

    /// The references in `<record_name ["blake3:..." ...]>`, at most `maximum` of them.
    pub fn record_content_ref_sequence(
        value: &super::PackedValue,
        spec: super::RecordField<'_>,
        maximum: u64,
    ) -> Result<super::Vec<super::ContentRef>, super::ViewError> {
        let maximum = maximum.to_usize(spec.field)?;
        let values = super::required_sequence_field(super::single_record_field(value, spec.record)?, spec.field)?;
        crate::bounded::ensure_count_at_most(values.len(), maximum, spec.field)?;
        values.iter().map(|item| super::required_content_ref(item, spec.field)).collect()
    }

    pub fn record_content_ref_strings(
        value: &super::PackedValue,
        spec: super::RecordField<'_>,
        maximum: u64,
    ) -> Result<super::Vec<super::String>, super::ViewError> {
        let refs = record_content_ref_sequence(value, spec, maximum)?;
        Ok(refs.into_iter().map(super::ContentRef::into_string).collect())
    }

    /// Content-reference denial format matching a legacy shell module's message.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum RefFormat {
        /// `{field} must be a canonical content ref: invalid harness artifact: {error}, got
        /// {value}`.
        Canonical,
        /// `{field} must be a canonical content ref, got {value}: invalid harness artifact:
        /// {error}, got {value}`.
        CanonicalWithValue,
        /// `{field} must be a canonical blake3 content ref: invalid harness artifact: {error}, got
        /// {value}`.
        CanonicalBlake3,
    }

    impl RefFormat {
        /// Checks that `value_ref` is a canonical `blake3:` content reference under this format.
        pub fn validate_ref(
            self,
            value_ref: &str,
            field: super::super::FieldLabel<'_>,
        ) -> Result<(), super::ViewError> {
            if !matches!(self, Self::Canonical) {
                crate::codec::require_non_empty(value_ref, field)?;
            }
            crate::identity::validate_ref(value_ref).map_err(|error| self.denial(field, value_ref, error))
        }

        /// Checks every reference in `refs` under this format, returning the first denial.
        pub fn validate_refs(self, refs: &[super::String], field: &str) -> Result<(), super::ViewError> {
            let label = super::super::FieldLabel(field);
            refs.iter().try_for_each(|value_ref| self.validate_ref(value_ref, label))
        }

        /// Checks an optional reference when present under this format.
        pub fn validate_optional_ref(self, value_ref: Option<&str>, field: &str) -> Result<(), super::ViewError> {
            let label = super::super::FieldLabel(field);
            value_ref.map_or(Ok(()), |value_ref| self.validate_ref(value_ref, label))
        }

        /// Reads a string from `value` and validates it as a canonical reference under this format.
        pub fn required_ref(self, value: &super::PackedValue, field: &str) -> Result<super::String, super::ViewError> {
            let reference = super::required_string_field(value, field)?;
            self.validate_ref(&reference, super::super::FieldLabel(field))?;
            Ok(reference)
        }

        fn denial(
            self,
            field: super::super::FieldLabel<'_>,
            value: &str,
            error: crate::identity::RefError,
        ) -> super::ViewError {
            let field = field.0.to_owned();
            let value = value.to_owned();
            match self {
                Self::Canonical => super::ViewError::ContentRef { field, value, error },
                Self::CanonicalWithValue => super::ViewError::ContentRefWithValue { field, value, error },
                Self::CanonicalBlake3 => super::ViewError::Blake3ContentRef { field, value, error },
            }
        }
    }
}
pub use pointers::*;

/// The single field of `<record_name x>`.
pub fn single_record_field<'a>(value: &'a PackedValue, record_name: &str) -> Result<&'a PackedValue, ViewError> {
    let [field] = simple_record_fields(value, record_name, 1)? else {
        return Err(ViewError::RecordShape {
            label: record_name.to_owned(),
            arity: 1,
        });
    };
    Ok(field)
}

fn required_str<'a>(value: &'a PackedValue, field: &str) -> Result<&'a str, ViewError> {
    value.as_str().ok_or_else(|| ViewError::ExpectedString {
        field: field.to_owned(),
    })
}

fn parse_ref(text: &str, field: super::FieldLabel<'_>) -> Result<ContentRef, ViewError> {
    ContentRef::parse(text).map_err(|error| ViewError::ContentRef {
        field: field.0.to_owned(),
        value: text.to_owned(),
        error,
    })
}

/// The string of a `<some "...">` whose reference was rejected.
fn some_text(value: &PackedValue) -> &str {
    value
        .symbol_record_fields(crate::identity::SOME_LABEL, 1)
        .and_then(<[_]>::first)
        .and_then(PackedValue::as_str)
        .unwrap_or_default()
}
