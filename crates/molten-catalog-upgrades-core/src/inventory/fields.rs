//! Field validation and record readers shared by the catalog and its agent console.
//!
//! Messages are the ones the shell's catalog parsers produced; `context` names the surface
//! (`catalog` or `catalog MCP`) where the two shells' messages differed only in that word.

use molten_preserves_core::model::*;
use molten_preserves_core::view::*;

use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const CHECK_STATUSES: [&str; 2] = ["pass", "fail"];

mod rules {
    use crate::failure::*;
    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    pub fn validate_non_empty(value: &str, field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
        if value.is_empty() {
            return Err(KernelError::invalid_harness(format!("{} must not be empty", field.as_str())));
        }
        Ok(())
    }

    // r[impl molten.runtime_spine.canonical_content_refs.migration]
    /// A non-empty canonical `blake3:` content reference.
    pub fn validate_ref(value_ref: &str, field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
        validate_non_empty(value_ref, field)?;
        molten_preserves_core::identity::validate_ref(value_ref).map_err(|error| {
            KernelError::invalid_harness(format!(
                "{} must be a canonical content ref, got {value_ref}: {}{error}, got {value_ref}",
                field.as_str(),
                molten_preserves_core::view::NESTED_INVALID_HARNESS_PREFIX
            ))
        })
    }

    pub fn validate_refs(refs: &[String], field: &str) -> Result<()> {
        molten_preserves_core::bounded::ensure_count_at_most(refs.len(), crate::inventory::MAX_CATALOG_REFS, field)?;
        let field_label = molten_preserves_core::view::FieldLabel(field);
        refs.iter().try_for_each(|value_ref| validate_ref(value_ref, field_label))
    }

    pub fn validate_decision(decision: &str, context: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
        if matches!(decision, "pass" | "deny") {
            return Ok(());
        }
        Err(KernelError::invalid_harness(format!("unsupported {} decision {decision}", context.as_str())))
    }
}

pub use self::rules::*;

pub fn simple_record<'a>(value: &'a PackedValue, label: &str, arity: u64) -> Result<&'a [PackedValue]> {
    Ok(molten_preserves_core::view::simple_record_fields(value, label, arity)?)
}

pub fn required_sequence<'a>(value: &'a PackedValue, field: &str) -> Result<&'a [PackedValue]> {
    Ok(molten_preserves_core::view::required_sequence_field(value, field)?)
}

pub fn required_string(value: &PackedValue, field: &str) -> Result<String> {
    Ok(molten_preserves_core::view::required_string_field(value, field)?)
}

pub fn required_ref(value: &PackedValue, field: &str) -> Result<String> {
    let text = required_string(value, field)?;
    validate_ref(&text, molten_preserves_core::view::FieldLabel(field))?;
    Ok(text)
}

/// `expected u64 for {field}`, or the shell's out-of-range text for an integer past `u64`.
pub fn required_u64(value: &PackedValue, field: &str) -> Result<u64> {
    let PackedValue::SignedInteger(integer) = value else {
        return Err(KernelError::invalid_harness(format!("expected u64 for {field}")));
    };
    integer.to_u64().ok_or_else(|| {
        let decimal = crate::migrations::decimal(integer);
        KernelError::invalid_harness(format!("u64 out of range for {field}: The value {decimal} is out of range"))
    })
}

/// The single field of `<label x>`.
pub fn record_field<'a>(value: &'a PackedValue, label: &str) -> Result<&'a PackedValue> {
    Ok(single_record_field(value, label)?)
}

pub fn record_string(value: &PackedValue, label: &str) -> Result<String> {
    required_string(record_field(value, label)?, label)
}

pub fn record_ref(value: &PackedValue, label: &str) -> Result<String> {
    required_ref(record_field(value, label)?, label)
}

mod composite {
    use alloc::collections::*;

    use molten_preserves_core::model::*;

    use super::*;
    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    pub fn record_optional_ref(value: &PackedValue, label: &str) -> Result<Option<String>> {
        parse_optional_ref_value(record_field(value, label)?)
    }

    pub fn record_ref_sequence(value: &PackedValue, label: &str) -> Result<Vec<String>> {
        let items = required_sequence(record_field(value, label)?, label)?;
        items.iter().map(|item| required_ref(item, label)).collect()
    }

    pub fn record_string_sequence(value: &PackedValue, label: &str) -> Result<Vec<String>> {
        let items = required_sequence(record_field(value, label)?, label)?;
        items.iter().map(|item| required_string(item, label)).collect()
    }

    pub fn record_u64(value: &PackedValue, label: &str) -> Result<u64> {
        required_u64(record_field(value, label)?, label)
    }

    /// `<none>`, `<some "blake3:...">`, or a bare reference string.
    pub fn parse_optional_ref_value(value: &PackedValue) -> Result<Option<String>> {
        if value.symbol_record_fields("none", 0).is_some() {
            return Ok(None);
        }
        let inner = value.symbol_record_fields("some", 1).map_or(value, |fields| &fields[0]);
        required_ref(inner, "optional ref").map(Some)
    }

    /// The check names of `<checks [<check name status> ...]>` whose statuses are `pass` or `fail`.
    pub fn parse_checks(value: &PackedValue, context: &str) -> Result<Vec<String>> {
        let label = format!("{context} checks");
        let checks = simple_record(value, "checks", 1)?;
        let items = required_sequence(&checks[0], &label)?;
        molten_preserves_core::bounded::ensure_count_at_most(
            items.len(),
            crate::inventory::MAX_CATALOG_CHECKS,
            &label,
        )?;
        let mut parsed = Vec::new();
        for item in items {
            let name = parse_check(item, context)?;
            molten_preserves_core::bounded::push(&mut parsed, name, crate::inventory::MAX_CATALOG_CHECKS, &label)?;
        }
        Ok(parsed)
    }

    fn parse_check(item: &PackedValue, context: &str) -> Result<String> {
        let check = simple_record(item, "check", 2)?;
        let name = required_string(&check[0], &format!("{context} check name"))?;
        let status = required_string(&check[1], &format!("{context} check status"))?;
        if !CHECK_STATUSES.contains(&status.as_str()) {
            return Err(KernelError::invalid_harness(format!("{context} check {name} has status {status}")));
        }
        Ok(name)
    }

    /// Requires check names only: this establishes record shape, not verification. Statuses,
    /// including a constant `pass` on a denial label, are producer-described; admission uses
    /// the decision and bound refs.
    pub fn require_check(
        checks: &[String],
        expected: &str,
        context: molten_preserves_core::view::FieldLabel<'_>,
    ) -> Result<()> {
        Ok(molten_preserves_core::codec::require_check(checks, expected, context)?)
    }

    pub fn require_schema(
        value: &PackedValue,
        expected: &str,
        context: molten_preserves_core::view::FieldLabel<'_>,
    ) -> Result<()> {
        let context = context.as_str();
        let actual = required_string(value, context)?;
        if actual == expected {
            return Ok(());
        }
        Err(KernelError::invalid_harness(format!("unsupported {context} schema {actual}; expected {expected}")))
    }

    pub fn sorted_unique(refs: &[String]) -> Vec<String> {
        refs.iter().cloned().collect::<BTreeSet<_>>().into_iter().collect()
    }

    /// `(name, "pass")` for every name.
    pub fn passing(names: &[&'static str]) -> Vec<(&'static str, &'static str)> {
        names.iter().map(|name| (*name, "pass")).collect()
    }

    /// A sequence of strings.
    pub fn strings_value(values: &[String]) -> PackedValue {
        molten_preserves_core::build::sequence(values.iter().map(molten_preserves_core::build::string).collect())
    }
}

pub use self::composite::*;

pub(crate) fn record_sequence_len(value: &PackedValue, label: &str) -> Result<usize> {
    Ok(required_sequence(record_field(value, label)?, label)?.len())
}

pub(crate) fn usize_to_u64(value: usize, label: &str) -> Result<u64> {
    u64::try_from(value).map_err(|_| KernelError::invalid_harness(format!("{label} count exceeds u64")))
}
