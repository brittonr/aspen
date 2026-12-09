//! Admission rules shared by the plugin record builders and parsers, each denying with the message
//! and class the `molten` shell produced.

use molten_preserves_core::bounded::*;
use molten_preserves_core::view::*;

use crate::extension::vocab::*;
use crate::failure::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// A parsed `<check name status>` list.
pub(crate) type Checks = [(String, String)];

fn deny(message: String) -> KernelError {
    KernelError::invalid_harness(message)
}

pub(crate) fn non_empty(value: &str, field: &str) -> Result<()> {
    if value.trim().is_empty() {
        Err(deny(format!("{field} must not be empty")))
    } else {
        Ok(())
    }
}

/// `{field} must be a canonical content ref: ...` for a string that is not a `blake3:` reference.
pub(crate) fn reference(value: &str, field: &str) -> Result<()> {
    molten_preserves_core::identity::validate_ref(value).map_err(|error| {
        KernelError::View(ViewError::ContentRef {
            field: field.to_owned(),
            value: value.to_owned(),
            error,
        })
    })
}

pub(crate) fn optional_reference(value: Option<&str>, field: &str) -> Result<()> {
    value.map_or(Ok(()), |value| reference(value, field))
}

pub(crate) fn references(values: &[String], field: &str) -> Result<()> {
    ensure_count_at_most(values.len(), MAX_PLUGIN_REFS, field)?;
    values.iter().try_for_each(|value| reference(value, field))
}

pub(crate) fn non_empty_references(values: &[String], field: &str) -> Result<()> {
    if values.is_empty() {
        return Err(deny(format!("{field} must not be empty")));
    }
    references(values, field)
}

pub(crate) fn diagnostics(values: &[String]) -> Result<()> {
    Ok(ensure_count_at_most(values.len(), MAX_PLUGIN_DIAGNOSTICS, "plugin diagnostics")?)
}

/// A stable id: non-empty, starting with `prefix`, from `[A-Za-z0-9:._-]`.
fn prefixed_id(value: &str, prefix: &str, noun: &str) -> Result<()> {
    non_empty(value, noun)?;
    if !value.starts_with(prefix) {
        return Err(deny(format!("{noun} {value} must start with {prefix}")));
    }
    let is_admitted = |character: char| character.is_ascii_alphanumeric() || matches!(character, ':' | '-' | '_' | '.');
    if !value.chars().all(is_admitted) {
        return Err(deny(format!("unsupported {noun} {value}")));
    }
    Ok(())
}

pub(crate) fn plugin_id(value: &str) -> Result<()> {
    prefixed_id(value, "plugin:", "plugin id")
}

pub(crate) fn contract_id(value: &str) -> Result<()> {
    prefixed_id(value, "plugin-extension:", "plugin extension id")
}

pub(crate) fn version(value: &str) -> Result<()> {
    non_empty(value, "plugin extension version")?;
    let is_admitted = |character: char| character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_');
    if !value.chars().all(is_admitted) {
        return Err(deny(format!("unsupported plugin extension version {value}")));
    }
    Ok(())
}

pub(crate) fn replay_class(value: &str) -> Result<()> {
    non_empty(value, "plugin extension replay class")
}

pub(crate) fn abi(value: &str) -> Result<()> {
    if value == PLUGIN_HOST_ABI_VERSION {
        return Ok(());
    }
    Err(deny(format!("unsupported plugin ABI {value}; expected {PLUGIN_HOST_ABI_VERSION}")))
}

pub(crate) fn lifecycle_operation(value: &str) -> Result<()> {
    match value {
        "init" | "start" | "health" | "stop" | "remove" | "upgrade" => Ok(()),
        _ => Err(deny(format!("unsupported plugin lifecycle operation {value}"))),
    }
}

pub(crate) fn lifecycle_callbacks(values: &[String]) -> Result<()> {
    ensure_count_at_most(values.len(), MAX_PLUGIN_CALLBACKS, "plugin lifecycle callbacks")?;
    if values.is_empty() {
        return Err(deny("plugin lifecycle callbacks must not be empty".to_owned()));
    }
    let mut seen = alloc::collections::BTreeSet::new();
    for value in values {
        lifecycle_operation(value)?;
        if !seen.insert(value.as_str()) {
            return Err(deny(format!("duplicate plugin lifecycle callback {value}")));
        }
    }
    Ok(())
}

pub(crate) fn health_status(value: &str) -> Result<()> {
    match value {
        "healthy" | "degraded" | "failed" => Ok(()),
        _ => Err(deny(format!("unsupported plugin health status {value}"))),
    }
}

pub(crate) fn host_abi_status(value: &str) -> Result<()> {
    match value {
        "ok" | "error" => Ok(()),
        _ => Err(deny(format!("unsupported plugin ABI result status {value}"))),
    }
}

pub(crate) fn decision(value: &str) -> Result<()> {
    match value {
        PLUGIN_DECISION_PASS | PLUGIN_DECISION_DENY => Ok(()),
        _ => Err(deny(format!("plugin receipt decision {value} must be pass or deny"))),
    }
}

pub(crate) fn check_status(checks: &Checks, expected: &str, status: &str, context: &str) -> Result<()> {
    match checks.iter().find(|(name, _)| name == expected) {
        Some((_, actual)) if actual == status => Ok(()),
        Some((_, actual)) => Err(deny(format!("{context} {expected} check has status {actual}, expected {status}"))),
        None => Err(deny(format!("{context} missing {expected} check"))),
    }
}

pub(crate) fn check_present(checks: &Checks, expected: &str, context: &str) -> Result<()> {
    if checks.iter().any(|(name, _)| name == expected) {
        return Ok(());
    }
    Err(deny(format!("{context} missing {expected} check")))
}

/// A pass decision carries no failed check; a deny decision names a failed check or a diagnostic.
pub(crate) fn coherence(decision: &str, checks: &Checks, diagnostics: &[String], context: &str) -> Result<()> {
    let has_failed_check = checks.iter().any(|(_, status)| status == PLUGIN_CHECK_FAIL);
    if decision == PLUGIN_DECISION_PASS && has_failed_check {
        return Err(deny(format!("{context} pass decision carries failed required checks")));
    }
    let is_unexplained_deny = decision == PLUGIN_DECISION_DENY && !has_failed_check && diagnostics.is_empty();
    if is_unexplained_deny {
        return Err(deny(format!("{context} deny decision requires failed checks or diagnostics")));
    }
    Ok(())
}

pub(crate) fn contains_all(supplied_refs: &[String], required_refs: &[String]) -> bool {
    required_refs.iter().all(|required| supplied_refs.contains(required))
}
