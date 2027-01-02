//! Field rules shared by every service record: service ids, vocabularies, references and bounds.

use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub const MAX_SERVICE_IDS: usize = 512;
pub const MAX_SERVICE_REFS: usize = 4096;
pub const MAX_SERVICE_DIAGNOSTICS: usize = 256;
pub const MAX_SERVICE_CHECKS: usize = 256;

const _: () = assert!(MAX_SERVICE_IDS <= 10_000);
const _: () = assert!(MAX_SERVICE_REFS <= 100_000);
const _: () = assert!(MAX_SERVICE_DIAGNOSTICS <= 10_000);
const _: () = assert!(MAX_SERVICE_CHECKS <= 10_000);

/// A service record denial carrying the shell's message.
pub(super) fn denied(message: impl Into<String>) -> KernelError {
    KernelError::Records(message.into())
}

#[derive(Debug, Clone, Copy)]
pub(super) struct MaxCount(pub(super) usize);

pub(super) fn validate_unit_ids(ids: &[String], field: &str) -> Result<()> {
    ensure_count_at_most(ids.len(), MaxCount(MAX_SERVICE_IDS), field)?;
    let label = molten_preserves_core::view::FieldLabel(field);
    ids.iter().try_for_each(|service_id| validate_unit_id(service_id, label))
}

pub(super) fn validate_unit_id(value: &str, field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    validate_non_empty(value, field)?;
    if value.starts_with("svc:") {
        Ok(())
    } else {
        Err(denied(format!("expected svc: service id for {}, got {value}", field.as_str())))
    }
}

pub(super) fn validate_state(state: &str) -> Result<()> {
    match state {
        "demanded" | "waiting" | "starting" | "ready" | "degraded" | "failed" | "stopped" => Ok(()),
        _ => Err(denied(format!("unsupported service state {state}"))),
    }
}

pub(super) fn validate_operation(operation: &str) -> Result<()> {
    match operation {
        "declare" | "demand" | "status" | "start" | "ready" | "fail" | "restart" | "stop" | "cleanup"
        | "dependency-wait" => Ok(()),
        _ => Err(denied(format!("unsupported service lifecycle operation {operation}"))),
    }
}

pub(super) fn validate_decision(decision: &str) -> Result<()> {
    match decision {
        "pass" | "deny" | "diagnostic" | "backoff" => Ok(()),
        _ => Err(denied(format!("unsupported service decision {decision}"))),
    }
}

pub(super) fn validate_propagation(propagation: &str) -> Result<()> {
    match propagation {
        "restart" | "stop" | "notify" | "ignore" => Ok(()),
        _ => Err(denied(format!("unsupported service failure propagation {propagation}"))),
    }
}

pub(super) fn validate_notification_policy(policy: &str) -> Result<()> {
    match policy {
        "failure" | "status" | "all" => Ok(()),
        _ => Err(denied(format!("unsupported service monitor notification policy {policy}"))),
    }
}

pub(super) fn validate_diagnostics(diagnostics: &[String]) -> Result<()> {
    ensure_count_at_most(diagnostics.len(), MaxCount(MAX_SERVICE_DIAGNOSTICS), "service diagnostics")?;
    let label = molten_preserves_core::view::FieldLabel("service diagnostic");
    diagnostics.iter().try_for_each(|diagnostic| validate_non_empty(diagnostic, label))
}

pub(super) fn validate_non_empty(value: &str, field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    if value.trim().is_empty() {
        Err(denied(format!("{} must not be empty", field.as_str())))
    } else {
        Ok(())
    }
}

pub(super) fn require_non_empty_refs(refs: &[String], field: &str) -> Result<()> {
    if refs.is_empty() {
        Err(denied(format!("{field} must not be empty")))
    } else {
        validate_refs(refs, field)
    }
}

pub(super) fn validate_refs(refs: &[String], field: &str) -> Result<()> {
    ensure_count_at_most(refs.len(), MaxCount(MAX_SERVICE_REFS), field)?;
    let label = molten_preserves_core::view::FieldLabel(field);
    refs.iter().try_for_each(|reference| require_ref(reference, label))
}

pub(super) fn validate_optional_ref(reference: Option<&str>, field: &str) -> Result<()> {
    reference.map_or(Ok(()), |reference| require_ref(reference, molten_preserves_core::view::FieldLabel(field)))
}

/// Denies a string that is not a canonical content reference, nesting the shell's rendered
/// reference failure in the message as the shell did.
pub(super) fn require_ref(reference: &str, field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    validate_content_ref(reference).map_err(|error| {
        denied(format!(
            "expected canonical content ref for {}, got {reference}: {}",
            field.as_str(),
            error.shell_display()
        ))
    })
}

pub(super) fn ensure_count_at_most(actual: usize, maximum: MaxCount, label: &str) -> Result<()> {
    if actual <= maximum.0 {
        Ok(())
    } else {
        Err(denied(format!("{label} count {actual} exceeds bound {}", maximum.0)))
    }
}
