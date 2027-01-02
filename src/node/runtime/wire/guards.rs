use super::super::*;

pub(in super::super) fn validate_adapter_operation(operation: &str) -> Result<()> {
    if matches!(operation, "start" | "verify" | "deny" | "shutdown") {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!("unsupported node adapter operation {operation}")))
    }
}

pub(in super::super) fn validate_control_operation(operation: &str) -> Result<()> {
    if matches!(operation, "status" | "install" | "run" | "gate" | "shutdown") {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!("unsupported node control operation {operation}")))
    }
}

pub(in super::super) fn validate_decision(decision: &str) -> Result<()> {
    if matches!(decision, "pass" | "deny") {
        Ok(())
    } else {
        Err(Failure::invalid_harness(format!("unsupported node runtime decision {decision}")))
    }
}

pub(in super::super) fn validate_ref(value_ref: &str, field: &str) -> Result<()> {
    validate_non_empty(value_ref, field)?;
    crate::codec::validate_content_ref(value_ref)
        .map_err(|error| Failure::invalid_harness(format!("{field} must be a canonical blake3 content ref: {error}")))
}

pub(in super::super) fn validate_refs(refs: &[String], field: &str) -> Result<()> {
    refs.iter().try_for_each(|value_ref| validate_ref(value_ref, field))
}

pub(in super::super) fn ensure_count_at_most(actual: usize, maximum: usize, field: &str) -> Result<()> {
    crate::bounded::ensure_count_at_most(actual, maximum, field)
}

pub(in super::super) fn push_bounded<T>(
    values: &mut impl crate::bounded::VecSink<T>,
    value: T,
    maximum: usize,
    field: &str,
) -> Result<()> {
    crate::bounded::push(values, value, maximum, field)
}

pub(in super::super) fn validate_non_empty(value: &str, field: &str) -> Result<()> {
    crate::codec::validate_non_empty(value, crate::codec::FieldLabel(field))
}

pub(in super::super) fn status(ok: bool) -> &'static str {
    if ok { "pass" } else { "fail" }
}
