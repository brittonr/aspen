//! The reconcile planner and reconcile-completion validation.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Evaluate a reconcile loop for a resource.
///
/// Compares desired state to observed state and produces a plan.
/// The core never reads logs, clocks, filesystems, or adapters.
pub fn evaluate_reconcile(input: &ReconcileInput) -> Result<ReconcilePlan> {
    require_ref(&input.resource_ref, FieldLabel("resource ref"))?;
    validate_non_empty(&input.resource_type, FieldLabel("resource type"))?;
    if input.generation == 0 {
        return Err(ResourceError::Denied(Denial::ZeroGeneration));
    }
    require_ref(&input.desired_state_ref, FieldLabel("desired state ref"))?;
    ensure_count_at_most("dependency", input.dependency_refs.len(), CountLimit(MAX_DEPENDENCIES))?;
    if input.retry_attempt > MAX_BACKOFF_ATTEMPTS {
        return Ok(ReconcilePlan::TerminalDenial {
            diagnostics: vec![format!("retry budget exhausted after {MAX_BACKOFF_ATTEMPTS} attempts")],
        });
    }
    // With no observed state yet, the plan creates it.
    let Some(observed_ref) = input.observed_state_summary_ref.as_deref() else {
        return Ok(ReconcilePlan::ActionPlan {
            effect_intents: vec![EffectIntent {
                kind: "create".to_string(),
                target_ref: input.resource_ref.clone(),
                payload_ref: input.desired_state_ref.clone(),
                admission_refs: Vec::new(),
            }],
            required_admission_refs: Vec::new(),
        });
    };
    if observed_ref == input.desired_state_ref {
        return Ok(ReconcilePlan::NoOp {
            reason: "desired and observed state match".to_string(),
            condition_candidates: vec!["Reconciled".to_string()],
        });
    }
    // Desired differs from observed: plan the corrective update.
    debug_assert!(input.generation > 0);
    debug_assert_ne!(observed_ref, input.desired_state_ref);
    Ok(ReconcilePlan::ActionPlan {
        effect_intents: vec![EffectIntent {
            kind: "update".to_string(),
            target_ref: input.resource_ref.clone(),
            payload_ref: input.desired_state_ref.clone(),
            admission_refs: input.authority_refs.clone(),
        }],
        required_admission_refs: input.authority_refs.clone(),
    })
}

/// Validate that a reconciliation completion claim is valid.
pub fn validate_reconcile_completion(input: &ReconcileCompletionInput) -> ReconcileCompletionDecision {
    if input.required_effect_intents.len() > MAX_EFFECT_INTENTS {
        return ReconcileCompletionDecision {
            pass: false,
            diagnostics: vec![format!(
                "required effect intent count {} exceeds maximum {MAX_EFFECT_INTENTS}",
                input.required_effect_intents.len(),
            )],
        };
    }
    let mut diagnostics = Vec::with_capacity(input.required_effect_intents.len().saturating_add(3));
    if input.claimed_generation != input.current_generation {
        diagnostics.push(format!(
            "stale generation: claimed {} but current is {}",
            input.claimed_generation, input.current_generation,
        ));
    }
    if !input.has_admitted_plan {
        diagnostics.push("no admitted plan for reconciliation".to_string());
    }
    // Every required effect intent must have a receipt.
    for required in &input.required_effect_intents {
        let has_receipt = input.has_effect_receipts.iter().any(|receipt| receipt.contains(required.as_str()));
        if !has_receipt {
            diagnostics.push(format!("missing effect receipt for: {required}"));
        }
    }
    if !input.has_status_update {
        diagnostics.push("status update required for reconciliation success".to_string());
    }
    let is_pass = diagnostics.is_empty();
    debug_assert!(input.required_effect_intents.len() <= MAX_EFFECT_INTENTS);
    debug_assert!(!is_pass || (input.has_admitted_plan && input.has_status_update));
    ReconcileCompletionDecision {
        pass: is_pass,
        diagnostics,
    }
}
