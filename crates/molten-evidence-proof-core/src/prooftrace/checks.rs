//! Per-step contract checks: canonical refs, decision vocabulary, check-name order and bounds.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
const MAX_CHECKS: usize = 32;
const MAX_DIAGNOSTICS: usize = 32;

/// The first failing step: how many steps were accepted and the state the trace reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StepFailure {
    pub(super) accepted_steps: usize,
    pub(super) final_state_ref: String,
    pub(super) diagnostic: String,
}

impl StepFailure {
    pub(super) fn new(accepted_steps: usize, final_state_ref: &str, diagnostic: impl Into<String>) -> Self {
        Self {
            accepted_steps,
            final_state_ref: final_state_ref.to_owned(),
            diagnostic: diagnostic.into(),
        }
    }
}

/// Progress position used to report a failing step's accepted count and reached state ref.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TracePosition<'a> {
    pub(super) accepted_steps: usize,
    pub(super) final_state_ref: &'a str,
}

pub(super) fn validate_step_contract<R>(
    index: usize,
    final_state_ref: &str,
    step: &super::Step<R>,
) -> Result<(), StepFailure> {
    let at = TracePosition {
        accepted_steps: index,
        final_state_ref,
    };
    validate_ref(&step.before_state_ref, molten_preserves_core::view::FieldLabel("proof trace before state"), at)?;
    validate_ref(&step.transition_ref, molten_preserves_core::view::FieldLabel("proof trace transition"), at)?;
    validate_ref(&step.after_state_ref, molten_preserves_core::view::FieldLabel("proof trace after state"), at)?;
    validate_ref(&step.receipt_ref, molten_preserves_core::view::FieldLabel("proof trace receipt"), at)?;
    validate_decision(&step.decision, at)?;
    validate_check_names(&step.check_names, index, final_state_ref)?;
    if step.diagnostics.len() > MAX_DIAGNOSTICS {
        return Err(StepFailure::new(index, final_state_ref, "proof trace diagnostics exceed bound"));
    }
    Ok(())
}

pub(super) fn validate_ref(
    reference: &str,
    label: molten_preserves_core::view::FieldLabel<'_>,
    at: TracePosition<'_>,
) -> Result<(), StepFailure> {
    crate::refs::validate_content_ref(reference).map_err(|error| {
        StepFailure::new(
            at.accepted_steps,
            at.final_state_ref,
            format!("{} ref is not canonical: {}", label.as_str(), error.nested()),
        )
    })
}

fn validate_decision(decision: &str, at: TracePosition<'_>) -> Result<(), StepFailure> {
    if decision == "pass" || decision == "deny" {
        Ok(())
    } else {
        Err(StepFailure::new(
            at.accepted_steps,
            at.final_state_ref,
            format!("proof trace decision must be pass or deny, got {decision}"),
        ))
    }
}

fn validate_check_names(
    check_names: &[String],
    accepted_steps: usize,
    final_state_ref: &str,
) -> Result<(), StepFailure> {
    if check_names.is_empty() {
        return Err(StepFailure::new(accepted_steps, final_state_ref, "proof trace checks must not be empty"));
    }
    if check_names.len() > MAX_CHECKS {
        return Err(StepFailure::new(accepted_steps, final_state_ref, "proof trace checks exceed bound"));
    }
    let mut prior: Option<&str> = None;
    for check_name in check_names {
        let diagnostic = if check_name.trim().is_empty() {
            Some("proof trace check names must be non-empty")
        } else if prior.is_some_and(|prior_check| prior_check >= check_name.as_str()) {
            Some("proof trace check names must be sorted and unique")
        } else {
            None
        };
        if let Some(diagnostic) = diagnostic {
            return Err(StepFailure::new(accepted_steps, final_state_ref, diagnostic));
        }
        prior = Some(check_name);
    }
    debug_assert!(!check_names.is_empty());
    debug_assert!(check_names.len() <= MAX_CHECKS);
    Ok(())
}
