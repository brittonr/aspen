//! Coordination record builders and readers over `PackedValue`, with the coordination shell's
//! denial messages.

mod builders {
    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    pub fn strings_sequence(values: &[String]) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::build::sequence(values.iter().map(molten_preserves_core::build::string).collect())
    }

    pub fn optional_value(
        value: Option<&molten_preserves_core::model::PackedValue>,
    ) -> molten_preserves_core::model::PackedValue {
        value.map_or_else(
            || molten_preserves_core::build::record("none", Vec::new()),
            |value| molten_preserves_core::build::record("some", vec![value.clone()]),
        )
    }

    pub fn optional_ref_value(value: Option<&str>) -> molten_preserves_core::model::PackedValue {
        value.map_or_else(
            || molten_preserves_core::build::record("none", Vec::new()),
            |value| molten_preserves_core::build::record("some", vec![molten_preserves_core::build::string(value)]),
        )
    }

    pub fn checks_value(checks: &[(&str, &str)]) -> molten_preserves_core::model::PackedValue {
        molten_preserves_core::build::checks_value(checks)
    }

    /// The `blake3:` identity of `value`.
    pub fn canonical_hash(value: &molten_preserves_core::model::PackedValue) -> String {
        molten_preserves_core::build::canonical_hash(value)
    }
}

mod primitives {
    use molten_preserves_core::bounded::PushLimited;

    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    /// The fields of `<label ...>` with exactly `arity` fields.
    pub fn simple_record<'a>(
        value: &'a molten_preserves_core::model::PackedValue,
        label: &str,
        arity: u64,
    ) -> crate::denial::Result<&'a [molten_preserves_core::model::PackedValue]> {
        value
            .symbol_record_fields(label, arity)
            .ok_or_else(|| invalid!("expected <{label} ...> with arity {arity}"))
    }

    pub fn required_string(
        value: &molten_preserves_core::model::PackedValue,
        field: &str,
    ) -> crate::denial::Result<String> {
        value.as_str().map(str::to_owned).ok_or_else(|| invalid!("expected string for {field}"))
    }

    pub fn required_u64(value: &molten_preserves_core::model::PackedValue, field: &str) -> crate::denial::Result<u64> {
        let number = crate::packed::as_u64(value).ok_or_else(|| invalid!("expected u64 for {field}"))?;
        number.map_err(|_| invalid!("u64 out of range for {field}"))
    }

    pub fn required_sequence<'a>(
        value: &'a molten_preserves_core::model::PackedValue,
        field: &str,
    ) -> crate::denial::Result<&'a [molten_preserves_core::model::PackedValue]> {
        type PackedValue = molten_preserves_core::model::PackedValue;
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
            | PackedValue::Embedded(_) => Err(invalid!("expected sequence for {field}")),
        }
    }

    /// The single field of `<label x>`.
    pub fn single_field<'a>(
        value: &'a molten_preserves_core::model::PackedValue,
        label: &str,
    ) -> crate::denial::Result<&'a molten_preserves_core::model::PackedValue> {
        Ok(&simple_record(value, label, 1)?[0])
    }

    /// `<checks [<check name status> ...]>` with statuses `pass`, `fail` or `diagnostic`.
    pub fn parse_checks(
        value: &molten_preserves_core::model::PackedValue,
    ) -> crate::denial::Result<Vec<(String, String)>> {
        let items = required_sequence(single_field(value, "checks")?, "coordination checks")?;
        molten_preserves_core::bounded::ensure_count_at_most(
            items.len(),
            crate::vocab::MAX_COORDINATION_CHECKS,
            "coordination checks",
        )?;
        let mut parsed = Vec::new();
        for item in items {
            let check = simple_record(item, "check", 2)?;
            let name = required_string(&check[0], "coordination check name")?;
            let status = required_string(&check[1], "coordination check status")?;
            if !matches!(status.as_str(), "pass" | "fail" | "diagnostic") {
                return Err(crate::denial::ControlError::Denied(
                    "coordination check status must be pass/fail/diagnostic",
                ));
            }
            parsed.push_limited((name, status), crate::vocab::MAX_COORDINATION_CHECKS, "coordination checks")?;
        }
        debug_assert_eq!(parsed.len(), items.len());
        debug_assert!(parsed.len() <= crate::vocab::MAX_COORDINATION_CHECKS);
        Ok(parsed)
    }

    pub fn require_check(
        checks: &[(String, String)],
        expected: &str,
        context: crate::refcheck::FieldLabel<'_>,
    ) -> crate::denial::Result<()> {
        if checks.iter().any(|(name, _)| name == expected) {
            return Ok(());
        }
        Err(invalid!("{} missing {expected} check", context.0))
    }

    pub fn require_schema(
        value: &molten_preserves_core::model::PackedValue,
        expected: &str,
        context: crate::refcheck::FieldLabel<'_>,
    ) -> crate::denial::Result<()> {
        let actual = required_string(value, context.0)?;
        if actual == expected {
            return Ok(());
        }
        Err(invalid!("unsupported {} schema {actual}; expected {expected}", context.0))
    }
}

mod fields {
    use molten_preserves_core::bounded::PushLimited;

    use super::primitives::*;
    #[cfg(not(test))]
    #[allow(unused_imports)]
    use crate::prelude::*;

    pub fn record_string(
        value: &molten_preserves_core::model::PackedValue,
        label: &str,
    ) -> crate::denial::Result<String> {
        required_string(single_field(value, label)?, label)
    }

    pub fn record_u64(value: &molten_preserves_core::model::PackedValue, label: &str) -> crate::denial::Result<u64> {
        required_u64(single_field(value, label)?, label)
    }

    pub fn record_ref(value: &molten_preserves_core::model::PackedValue, label: &str) -> crate::denial::Result<String> {
        let reference = record_string(value, label)?;
        crate::refcheck::validate_ref(&reference, crate::refcheck::FieldLabel(label))?;
        Ok(reference)
    }

    pub fn record_optional_ref(
        value: &molten_preserves_core::model::PackedValue,
        label: &str,
    ) -> crate::denial::Result<Option<String>> {
        let Some(inner) = record_optional_value(value, label)? else {
            return Ok(None);
        };
        let reference = required_string(&inner, label)?;
        crate::refcheck::validate_ref(&reference, crate::refcheck::FieldLabel(label))?;
        Ok(Some(reference))
    }

    pub fn record_optional_value(
        value: &molten_preserves_core::model::PackedValue,
        label: &str,
    ) -> crate::denial::Result<Option<molten_preserves_core::model::PackedValue>> {
        let option = single_field(value, label)?;
        if option.symbol_record_fields("none", 0).is_some() {
            return Ok(None);
        }
        Ok(Some(simple_record(option, "some", 1)?[0].clone()))
    }

    pub fn record_string_sequence(
        value: &molten_preserves_core::model::PackedValue,
        label: &str,
    ) -> crate::denial::Result<Vec<String>> {
        let items = required_sequence(single_field(value, label)?, label)?;
        molten_preserves_core::bounded::ensure_count_at_most(items.len(), crate::vocab::MAX_COORDINATION_REFS, label)?;
        let mut values = Vec::new();
        for item in items {
            values.push_limited(required_string(item, label)?, crate::vocab::MAX_COORDINATION_REFS, label)?;
        }
        Ok(values)
    }

    pub fn record_ref_sequence(
        value: &molten_preserves_core::model::PackedValue,
        label: &str,
    ) -> crate::denial::Result<Vec<String>> {
        let values = record_string_sequence(value, label)?;
        crate::refcheck::validate_refs(&values, label)?;
        Ok(values)
    }

    pub fn record_value_sequence(
        value: &molten_preserves_core::model::PackedValue,
        label: &str,
    ) -> crate::denial::Result<Vec<molten_preserves_core::model::PackedValue>> {
        let items = required_sequence(single_field(value, label)?, label)?;
        molten_preserves_core::bounded::ensure_count_at_most(items.len(), crate::vocab::MAX_COORDINATION_ITEMS, label)?;
        Ok(items.to_vec())
    }
}

pub use self::builders::*;
pub use self::fields::*;
pub use self::primitives::*;
