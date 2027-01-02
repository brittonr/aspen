//! The `retention-receipt` boundary schema: the field contract every stored receipt must satisfy
//! before it is decoded, with the denials of the shell boundary-schema validator.
//!
//! The schema reference in every denial is the canonical identity of the
//! `preserves-boundary-schema-artifact-v1` value describing this contract.

use molten_preserves_core::model::*;
use molten_preserves_core::view::*;

use crate::codec::shapes::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// `preserves_schema::PRESERVES_SCHEMA_SPEC_VERSION` of the schema crate the shell pins.
const SCHEMA_SPEC_VERSION: &str = "0.4.2";
const FAMILY: &str = "retention-receipt";
const VERSION: &str = "v1";
const RECORD_LABEL: &str = "retention-receipt-v1";

/// The contract of one receipt field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
enum FieldKind {
    SchemaId,
    DecisionRecord,
    StableIdRecord,
    ObjectRecord,
    RefRecord,
    UniqueRefSequenceRecord,
    OptionalRefRecord,
    StringSequenceRecord,
    RefSequenceRecord,
    ChecksRecord,
}

/// The receipt record arity; `FIELDS` has exactly this many entries.
const ARITY: u64 = 14;

const FIELDS: [(&str, FieldKind); 14] = [
    ("schema-id", FieldKind::SchemaId),
    ("decision", FieldKind::DecisionRecord),
    ("action", FieldKind::StableIdRecord),
    ("object", FieldKind::ObjectRecord),
    ("class", FieldKind::StableIdRecord),
    ("requester", FieldKind::RefRecord),
    ("index", FieldKind::RefRecord),
    ("pins", FieldKind::UniqueRefSequenceRecord),
    ("retained", FieldKind::UniqueRefSequenceRecord),
    ("remote", FieldKind::UniqueRefSequenceRecord),
    ("tombstone", FieldKind::OptionalRefRecord),
    ("diagnostics", FieldKind::StringSequenceRecord),
    ("policy", FieldKind::RefSequenceRecord),
    ("checks", FieldKind::ChecksRecord),
];

impl FieldKind {
    fn name(self) -> &'static str {
        match self {
            Self::SchemaId => "schema-id",
            Self::DecisionRecord => "decision-record",
            Self::StableIdRecord => "stable-id-record",
            Self::ObjectRecord => "object-record",
            Self::RefRecord => "ref-record",
            Self::UniqueRefSequenceRecord => "unique-ref-sequence-record",
            Self::OptionalRefRecord => "optional-ref-record",
            Self::StringSequenceRecord => "string-sequence-record",
            Self::RefSequenceRecord => "ref-sequence-record",
            Self::ChecksRecord => "checks-record",
        }
    }

    fn constraints(self) -> &'static [&'static str] {
        match self {
            Self::SchemaId => &["schema-id", "exact-current-schema"],
            Self::DecisionRecord => &["record", "string", "decision-pass-or-deny"],
            Self::StableIdRecord => &["record", "string", "stable-id"],
            Self::ObjectRecord => &["record", "object-ref-and-kind"],
            Self::RefRecord => &["record", "content-ref"],
            Self::UniqueRefSequenceRecord => &["record", "sequence", "content-ref-items", "unique"],
            Self::OptionalRefRecord => &["record", "optional-content-ref"],
            Self::StringSequenceRecord => &["record", "sequence", "string-items"],
            Self::RefSequenceRecord => &["record", "sequence", "content-ref-items"],
            Self::ChecksRecord => &["record", "checks", "unique-check-names", "known-check-status"],
        }
    }
}

/// The `preserves-boundary-schema-artifact-v1` value whose identity names this contract.
fn artifact_value() -> PackedValue {
    let fields = FIELDS.iter().map(|(label, kind)| field_value(label, *kind)).collect();
    molten_preserves_core::build::record("preserves-boundary-schema-artifact-v1", vec![
        tagged_text(FieldLabel("family"), FAMILY),
        tagged_text(FieldLabel("version"), VERSION),
        tagged_text(FieldLabel("preserves-schema-version"), SCHEMA_SPEC_VERSION),
        tagged_text(FieldLabel("record-label"), RECORD_LABEL),
        tagged_text(FieldLabel("schema-id"), molten_preserves_core::schema::RETENTION_RECEIPT_SCHEMA),
        crate::codec::shapes::tagged("arity", molten_preserves_core::build::u64_value(ARITY)),
        crate::codec::shapes::tagged("fields", molten_preserves_core::build::sequence(fields)),
    ])
}

fn field_value(label: &str, kind: FieldKind) -> PackedValue {
    let constraints = kind.constraints().iter().map(molten_preserves_core::build::string);
    molten_preserves_core::build::record("field", vec![
        tagged_text(FieldLabel("label"), label),
        tagged_text(FieldLabel("kind"), kind.name()),
        crate::codec::shapes::tagged("constraints", molten_preserves_core::build::sequence(constraints.collect())),
    ])
}

/// The reference every denial names.
struct Contract {
    schema_ref: String,
}

impl Contract {
    fn deny(&self, detail: &str) -> crate::failure::KernelError {
        crate::failure::KernelError::invalid_harness(format!("{FAMILY} schema validation deny: {detail}"))
    }

    fn deny_field(&self, label: FieldLabel<'_>, expected: &str) -> crate::failure::KernelError {
        self.deny(&format!("field {} expected {expected} using schema {}", label.as_str(), self.schema_ref))
    }

    fn deny_ref(
        &self,
        label: FieldLabel<'_>,
        value: &str,
        error: molten_preserves_core::identity::RefError,
    ) -> crate::failure::KernelError {
        let failure = crate::failure::KernelError::invalid_harness(format!("{error}, got {value}")).failure_text();
        self.deny(&format!(
            "field {} expected canonical content ref string using schema {}: {failure}",
            label.as_str(),
            self.schema_ref
        ))
    }

    fn fields<'a>(&self, value: &'a PackedValue, label: &str, arity: u64) -> crate::failure::Result<&'a [PackedValue]> {
        value.symbol_record_fields(label, arity).ok_or_else(|| {
            self.deny(&format!(
                "field {label} must be <{label} ...> with arity {arity} using schema {}",
                self.schema_ref
            ))
        })
    }

    fn single<'a>(&self, value: &'a PackedValue, label: &str) -> crate::failure::Result<&'a PackedValue> {
        let fields = self.fields(value, label, 1)?;
        fields.first().ok_or_else(|| self.deny_field(FieldLabel(label), "record"))
    }

    fn text<'a>(&self, value: &'a PackedValue, label: &str) -> crate::failure::Result<&'a str> {
        value.as_str().ok_or_else(|| self.deny_field(FieldLabel(label), "string"))
    }

    fn items<'a>(&self, value: &'a PackedValue, label: &str) -> crate::failure::Result<&'a [PackedValue]> {
        molten_preserves_core::view::required_sequence_field(value, label)
            .map_err(|_| self.deny_field(FieldLabel(label), "sequence"))
    }

    fn content_ref<'a>(&self, value: &'a PackedValue, label: &str) -> crate::failure::Result<&'a str> {
        let reference =
            value.as_str().ok_or_else(|| self.deny_field(FieldLabel(label), "canonical content ref string"))?;
        molten_preserves_core::identity::validate_ref(reference)
            .map_err(|error| self.deny_ref(FieldLabel(label), reference, error))?;
        Ok(reference)
    }
}

/// Validates `value` against the retention-receipt boundary schema, field by field.
// r[impl molten.resources.no_std_retention_and_resources_kernels]
pub fn check_receipt_boundary(value: &PackedValue) -> crate::failure::Result<()> {
    let contract = Contract {
        schema_ref: molten_preserves_core::build::canonical_hash(&artifact_value()),
    };
    let arity = ARITY;
    let fields = value.symbol_record_fields(RECORD_LABEL, arity).ok_or_else(|| {
        contract.deny(&format!("expected <{RECORD_LABEL} ...> with arity {arity} using schema {}", contract.schema_ref))
    })?;
    for (field, (label, kind)) in fields.iter().zip(FIELDS.iter()) {
        check_field(&contract, field, label, *kind)?;
    }
    Ok(())
}

fn check_field(contract: &Contract, value: &PackedValue, label: &str, kind: FieldKind) -> crate::failure::Result<()> {
    match kind {
        FieldKind::SchemaId => check_schema_id(contract, value),
        FieldKind::DecisionRecord => {
            let text = contract.text(contract.single(value, label)?, label)?;
            molten_preserves_core::view::Decision::parse(text).map(|_| ()).map_err(|error| {
                let failure = crate::failure::KernelError::from(error).failure_text();
                contract
                    .deny(&format!("field {label} expected decision using schema {}: {failure}", contract.schema_ref))
            })
        }
        FieldKind::StableIdRecord => {
            let text = contract.text(contract.single(value, label)?, label)?;
            molten_preserves_core::view::validate_stable_id(text, FieldLabel(label)).map_err(|error| {
                let failure = crate::failure::KernelError::from(error).failure_text();
                contract
                    .deny(&format!("field {label} expected stable id using schema {}: {failure}", contract.schema_ref))
            })
        }
        FieldKind::ObjectRecord => {
            let fields = contract.fields(value, label, 2)?;
            let (Some(reference), Some(kind)) = (fields.first(), fields.get(1)) else {
                return Err(contract.deny_field(FieldLabel(label), "object-ref-and-kind"));
            };
            contract.content_ref(reference, label)?;
            contract.text(kind, label).map(|_| ())
        }
        FieldKind::RefRecord => contract.content_ref(contract.single(value, label)?, label).map(|_| ()),
        FieldKind::UniqueRefSequenceRecord => check_ref_sequence(contract, value, label, true),
        FieldKind::RefSequenceRecord => check_ref_sequence(contract, value, label, false),
        FieldKind::OptionalRefRecord => check_optional_ref(contract, contract.single(value, label)?, label),
        FieldKind::StringSequenceRecord => {
            for item in contract.items(contract.single(value, label)?, label)? {
                contract.text(item, label)?;
            }
            Ok(())
        }
        FieldKind::ChecksRecord => check_checks(contract, contract.single(value, label)?, label),
    }
}

fn check_schema_id(contract: &Contract, value: &PackedValue) -> crate::failure::Result<()> {
    let actual = value
        .as_str()
        .ok_or_else(|| contract.deny(&format!("schema field must be a string for schema {}", contract.schema_ref)))?;
    let expected = molten_preserves_core::schema::RETENTION_RECEIPT_SCHEMA;
    if actual == expected {
        return Ok(());
    }
    Err(contract.deny(&format!("unsupported schema {actual} expected {expected} using schema {}", contract.schema_ref)))
}

fn check_ref_sequence(
    contract: &Contract,
    value: &PackedValue,
    label: &str,
    is_unique: bool,
) -> crate::failure::Result<()> {
    let items = contract.items(contract.single(value, label)?, label)?;
    let mut seen = alloc::collections::BTreeSet::new();
    for item in items {
        let reference = contract.content_ref(item, label)?;
        if is_unique && !seen.insert(reference) {
            return Err(
                contract.deny(&format!("field {label} duplicate ref {reference} using schema {}", contract.schema_ref))
            );
        }
    }
    Ok(())
}

fn check_optional_ref(contract: &Contract, value: &PackedValue, label: &str) -> crate::failure::Result<()> {
    let field_label = FieldLabel(label);
    match molten_preserves_core::identity::decode_optional_ref(value) {
        Ok(_) => Ok(()),
        Err(molten_preserves_core::identity::OptionalRefError::Shape) => {
            Err(contract.deny_field(field_label, "<none> or <some content-ref>"))
        }
        Err(molten_preserves_core::identity::OptionalRefError::NotString) => {
            Err(contract.deny_field(field_label, "canonical content ref string"))
        }
        Err(molten_preserves_core::identity::OptionalRefError::InvalidRef(error)) => {
            let text = value
                .symbol_record_fields(molten_preserves_core::identity::SOME_LABEL, 1)
                .and_then(<[_]>::first)
                .and_then(PackedValue::as_str)
                .ok_or_else(|| contract.deny_field(field_label, "<none> or <some content-ref>"))?;
            Err(contract.deny_ref(field_label, text, error))
        }
    }
}

fn check_checks(contract: &Contract, value: &PackedValue, label: &str) -> crate::failure::Result<()> {
    let field_label = FieldLabel(label);
    let mut seen = alloc::collections::BTreeSet::new();
    for item in contract.items(value, label)? {
        let Some([name, status]) = item.symbol_record_fields("check", 2) else {
            return Err(contract.deny_field(field_label, "<check string string>"));
        };
        let name = contract.text(name, "check name")?;
        let status = contract.text(status, "check status")?;
        if !seen.insert(name) {
            return Err(contract.deny(&format!("duplicate check {name} using schema {}", contract.schema_ref)));
        }
        molten_preserves_core::view::CheckStatus::parse(status).map_err(|error| {
            let failure = crate::failure::KernelError::from(error).failure_text();
            contract.deny(&format!("unsupported check status using schema {}: {failure}", contract.schema_ref))
        })?;
    }
    Ok(())
}
