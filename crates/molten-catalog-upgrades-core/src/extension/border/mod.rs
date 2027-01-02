//! The plugin hostcall-receipt and extension-contract boundary schemas: the field contract a record
//! must satisfy before it is decoded, with the denials of the shell's boundary-schema validator.
//! Every denial names the schema by the identity of its `preserves-boundary-schema-artifact-v1`
//! value.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod kinds;
mod verify;

use molten_preserves_core::model::*;

use crate::failure::*;

/// Denials of one schema validation, each naming the family and the schema ref.
pub(crate) struct Judge {
    family: &'static str,
    schema_ref: String,
}

impl Judge {
    fn deny(&self, detail: &str) -> KernelError {
        KernelError::invalid_harness(format!("{} schema validation deny: {detail}", self.family))
    }

    /// `field {label} expected {expected} using schema {ref}`.
    fn deny_field(&self, label: molten_preserves_core::view::FieldLabel<'_>, expected: &str) -> KernelError {
        self.deny(&format!("field {} expected {expected} using schema {}", label.as_str(), self.schema_ref))
    }

    /// A denial wrapping a nested invalid-harness failure.
    fn deny_nested(&self, detail: &str, nested: KernelError) -> KernelError {
        self.deny(&format!("{detail} using schema {}: {}", self.schema_ref, nested.failure_text()))
    }

    fn record<'a>(&self, value: &'a PackedValue, label: &str, arity: u64) -> Result<&'a [PackedValue]> {
        value.symbol_record_fields(label, arity).ok_or_else(|| {
            self.deny(&format!(
                "field {label} must be <{label} ...> with arity {arity} using schema {}",
                self.schema_ref
            ))
        })
    }

    fn single<'a>(&self, value: &'a PackedValue, label: &str) -> Result<&'a PackedValue> {
        let [field] = self.record(value, label, 1)? else {
            return Err(self.deny_field(molten_preserves_core::view::FieldLabel(label), "record"));
        };
        Ok(field)
    }

    fn text<'a>(&self, value: &'a PackedValue, label: &str) -> Result<&'a str> {
        value
            .as_str()
            .ok_or_else(|| self.deny_field(molten_preserves_core::view::FieldLabel(label), "string"))
    }

    fn items<'a>(&self, value: &'a PackedValue, label: &str) -> Result<&'a [PackedValue]> {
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
            | PackedValue::Embedded(_) => {
                Err(self.deny_field(molten_preserves_core::view::FieldLabel(label), "sequence"))
            }
        }
    }

    fn content_ref<'a>(&self, value: &'a PackedValue, label: &str) -> Result<&'a str> {
        let reference = value.as_str().ok_or_else(|| {
            self.deny_field(molten_preserves_core::view::FieldLabel(label), "canonical content ref string")
        })?;
        molten_preserves_core::identity::validate_ref(reference).map_err(|error| {
            let nested = KernelError::invalid_harness(format!("{error}, got {reference}"));
            self.deny_nested(&format!("field {label} expected canonical content ref string"), nested)
        })?;
        Ok(reference)
    }
}

fn check(value: &PackedValue, spec: &kinds::Spec) -> Result<()> {
    let judge = Judge {
        family: spec.family,
        schema_ref: molten_preserves_core::build::canonical_hash(&spec.artifact_value()),
    };
    let (label, arity) = (spec.record_label, spec.arity);
    let fields = value.symbol_record_fields(label, arity).ok_or_else(|| {
        judge.deny(&format!("expected <{label} ...> with arity {arity} using schema {}", judge.schema_ref))
    })?;
    for (field, (label, kind)) in fields.iter().zip(spec.fields) {
        verify::field(&judge, field, molten_preserves_core::view::FieldLabel(label), *kind, spec.schema_id)?;
    }
    Ok(())
}

/// Validates a `plugin-hostcall-receipt-v1` record against its boundary schema.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn check_hostcall_receipt(value: &PackedValue) -> Result<()> {
    check(value, &kinds::HOSTCALL_RECEIPT)
}

/// Validates a `plugin-extension-contract-v1` record against its boundary schema.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn check_contract(value: &PackedValue) -> Result<()> {
    check(value, &kinds::CONTRACT)
}

/// The identities of the hostcall-receipt and extension-contract boundary schemas.
pub fn schema_refs() -> [String; 2] {
    [
        molten_preserves_core::build::canonical_hash(&kinds::HOSTCALL_RECEIPT.artifact_value()),
        molten_preserves_core::build::canonical_hash(&kinds::CONTRACT.artifact_value()),
    ]
}
