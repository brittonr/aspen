//! State-machine proof traces: an ordered run of receipt-backed transitions from an initial to a
//! final state ref.
//!
//! The kernel checks the state-ref chain, each step's contract, and the binding between a step and
//! its receipt. Receipt validation itself enters through [`StepReceiptVerifier`], so the shell
//! binds the lifecycle transition-receipt validator while this crate links no receipt codec.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod checks;

use checks::*;

const MAX_STEPS: usize = 128;

/// One accepted transition, carrying the receipt evidence `R` the shell verifies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step<R> {
    pub before_state_ref: String,
    pub transition_ref: String,
    pub after_state_ref: String,
    pub check_names: Vec<String>,
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub receipt_ref: String,
    pub receipt: R,
}

/// A proof trace over borrowed steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run<'a, R> {
    pub initial_state_ref: &'a str,
    pub final_state_ref: &'a str,
    pub steps: &'a [Step<R>],
}

/// The trace decision and its rendered summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Validation {
    pub decision: String,
    pub accepted_steps: usize,
    pub final_state_ref: String,
    pub diagnostics: Vec<String>,
    pub summary: String,
}

/// What a verified receipt binds: the transition it covers, its decision and its diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiptBinding {
    pub transition_ref: String,
    pub decision: String,
    pub diagnostics: Vec<String>,
}

/// Verifies one step's receipt evidence against the step's receipt ref.
pub trait StepReceiptVerifier<R> {
    type Error: core::fmt::Display;

    fn verify(&self, receipt: &R, receipt_ref: &str) -> Result<ReceiptBinding, Self::Error>;
}

/// Validates a proof trace; a refusal is a `deny` validation naming the first failing step.
// r[impl molten.evidence_gates.no_std_evidence_proof_kernel]
pub fn validate<R, V: StepReceiptVerifier<R>>(trace: &Run<'_, R>, verifier: &V) -> Validation {
    match validate_inner(trace, verifier) {
        Ok(accepted_steps) => validation(ValidationOutcome {
            decision: "pass",
            accepted_steps,
            final_state_ref: trace.final_state_ref,
            diagnostics: Vec::new(),
        }),
        Err(failure) => validation(ValidationOutcome {
            decision: "deny",
            accepted_steps: failure.accepted_steps,
            final_state_ref: &failure.final_state_ref,
            diagnostics: vec![failure.diagnostic],
        }),
    }
}

fn validate_inner<R, V: StepReceiptVerifier<R>>(trace: &Run<'_, R>, verifier: &V) -> Result<usize, StepFailure> {
    if trace.steps.is_empty() {
        return Err(StepFailure::new(0, trace.initial_state_ref, "proof trace must contain at least one step"));
    }
    if trace.steps.len() > MAX_STEPS {
        return Err(StepFailure::new(0, trace.initial_state_ref, "proof trace step count exceeds bound"));
    }
    let start = checks::TracePosition {
        accepted_steps: 0,
        final_state_ref: trace.initial_state_ref,
    };
    checks::validate_ref(
        trace.initial_state_ref,
        molten_preserves_core::view::FieldLabel("proof trace initial state"),
        start,
    )?;
    checks::validate_ref(
        trace.final_state_ref,
        molten_preserves_core::view::FieldLabel("proof trace final state"),
        start,
    )?;

    let mut expected_before = trace.initial_state_ref;
    for (index, step) in trace.steps.iter().enumerate() {
        if step.before_state_ref != expected_before {
            return Err(StepFailure::new(
                index,
                expected_before,
                format!(
                    "proof trace step {index} before-state mismatch: got {}, expected {expected_before}",
                    step.before_state_ref
                ),
            ));
        }
        checks::validate_step_contract(index, expected_before, step)?;
        validate_step_receipt(index, expected_before, step, verifier)?;
        expected_before = &step.after_state_ref;
    }

    if expected_before != trace.final_state_ref {
        return Err(StepFailure::new(
            trace.steps.len(),
            expected_before,
            format!("proof trace final-state mismatch: got {expected_before}, expected {}", trace.final_state_ref),
        ));
    }
    debug_assert_eq!(expected_before, trace.final_state_ref);
    debug_assert!(trace.steps.len() <= MAX_STEPS);
    Ok(trace.steps.len())
}

fn validate_step_receipt<R, V: StepReceiptVerifier<R>>(
    index: usize,
    final_state_ref: &str,
    step: &Step<R>,
    verifier: &V,
) -> Result<(), StepFailure> {
    let binding = verifier.verify(&step.receipt, &step.receipt_ref).map_err(|error| {
        StepFailure::new(index, final_state_ref, format!("proof trace step {index} receipt invalid: {error}"))
    })?;
    let mismatch = if binding.transition_ref != step.transition_ref {
        Some("transition ref does not match receipt")
    } else if binding.decision != step.decision {
        Some("decision does not match receipt")
    } else if binding.diagnostics != step.diagnostics {
        Some("diagnostics do not match receipt")
    } else {
        None
    };
    match mismatch {
        Some(detail) => Err(StepFailure::new(index, final_state_ref, format!("proof trace step {index} {detail}"))),
        None => {
            debug_assert_eq!(binding.transition_ref, step.transition_ref);
            debug_assert_eq!(binding.decision, step.decision);
            Ok(())
        }
    }
}

struct ValidationOutcome<'a> {
    decision: &'a str,
    accepted_steps: usize,
    final_state_ref: &'a str,
    diagnostics: Vec<String>,
}

fn validation(outcome: ValidationOutcome<'_>) -> Validation {
    Validation {
        summary: format!(
            "state-machine-proof-trace decision={} accepted_steps={} final_state_ref={} diagnostics={}",
            outcome.decision,
            outcome.accepted_steps,
            outcome.final_state_ref,
            outcome.diagnostics.join("|")
        ),
        decision: outcome.decision.to_owned(),
        accepted_steps: outcome.accepted_steps,
        final_state_ref: outcome.final_state_ref.to_owned(),
        diagnostics: outcome.diagnostics,
    }
}

#[cfg(test)]
mod tests;
