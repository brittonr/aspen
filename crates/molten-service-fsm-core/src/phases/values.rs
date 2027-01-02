//! Shared lifecycle bounds, reference checks and canonical value fragments.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::records::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(crate) const MAX_REFS: usize = 1024;
pub(crate) const MAX_DIAGNOSTICS: usize = 32;
pub(crate) const SERVICE_READINESS_BASE_REF_COUNT: usize = 2;

const _: () = assert!(MAX_REFS <= 100_000);
const _: () = assert!(MAX_DIAGNOSTICS <= 100_000);

/// The shell's invalid-harness lifecycle denial.
pub(crate) fn denial(message: impl Into<String>) -> KernelError {
    KernelError::Lifecycle(message.into())
}

pub(crate) fn require_ref(reference: &str, field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    if reference.is_empty() {
        return Err(denial(format!("{} must not be empty", field.as_str())));
    }
    validate_content_ref(reference)
        .map_err(|_| denial(format!("{} must be a valid content ref, got {reference}", field.as_str())))
}

pub(crate) fn validate_non_empty(value: &str, field: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    if value.is_empty() {
        return Err(denial(format!("{} must not be empty", field.as_str())));
    }
    Ok(())
}

/// Denies more than [`MAX_REFS`] refs, a malformed ref, or refs that are not strictly ascending.
pub(crate) fn validate_refs(label: &str, refs: &[String]) -> Result<()> {
    if refs.len() > MAX_REFS {
        return Err(denial(format!("{label} refs exceed lifecycle bound")));
    }
    let mut prior: Option<&str> = None;
    for reference in refs {
        validate_content_ref(reference)?;
        if prior.is_some_and(|prior_ref| prior_ref >= reference.as_str()) {
            return Err(denial(format!("{label} refs must be sorted and unique")));
        }
        prior = Some(reference);
    }
    Ok(())
}

/// `pass` (or `approve`) when nothing was diagnosed, `deny` otherwise.
pub(crate) fn decision_for(diagnostics: &[String], approve: &'static str) -> &'static str {
    if diagnostics.is_empty() { approve } else { "deny" }
}

pub(crate) fn strings_sequence(values: &[String]) -> PackedValue {
    sequence(values.iter().map(string).collect())
}

/// `<entity kind id>`.
pub(crate) fn entity_value(kind: super::vocabulary::EntityKind, id: &str) -> PackedValue {
    record("entity", vec![string(kind.as_str()), string(id)])
}

/// `<label [ref ...]>`.
pub(crate) fn refs_field(label: &str, refs: &[String]) -> PackedValue {
    record(label, vec![refs_sequence(refs)])
}

/// `<logical-step n>`.
pub(crate) fn logical_step_field(logical_step: u64) -> PackedValue {
    record("logical-step", vec![u64_value(logical_step)])
}

/// The decision, diagnostics, logical step and check trailer every lifecycle receipt ends with.
pub(crate) fn receipt_trailer(decision: &str, diagnostics: &[String], logical_step: u64) -> [PackedValue; 4] {
    [
        molten_dataspace_core::datum::labelled_string(molten_preserves_core::view::FieldLabel("decision"), decision),
        record("diagnostics", vec![strings_sequence(diagnostics)]),
        logical_step_field(logical_step),
        lifecycle_checks(),
    ]
}

/// The lifecycle check set every lifecycle record carries.
pub(crate) fn lifecycle_checks() -> PackedValue {
    record("checks", vec![
        true_value(),
        sequence(vec![
            string("molten-lifecycle-local-semantics"),
            string("no-otp-compatibility-claim"),
            string("canonical-transition-evidence"),
        ]),
    ])
}

pub(crate) fn restart_window_value(window: Option<&RestartWindow>) -> PackedValue {
    match window {
        Some(window) => record("restart-window", vec![
            u64_value(window.start_step),
            u64_value(window.end_step),
            u64_value(window.max_restarts),
        ]),
        None => record("restart-window-none", Vec::new()),
    }
}
