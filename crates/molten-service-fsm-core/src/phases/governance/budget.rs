//! Restart decisions with bounded, named backoff profiles.

use super::health::*;
use crate::denial::*;
use crate::phases::values::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const MAX_BACKOFF_PROFILES: usize = 32;
const MAX_RESTART_ATTEMPTS: u64 = 1_000;
const _: () = assert!(MAX_BACKOFF_PROFILES > 0);
const _: () = assert!(MAX_RESTART_ATTEMPTS > 0);

/// Input for a restart decision.
#[derive(Debug, Clone, PartialEq)]
pub struct RestartDecisionInput {
    pub entity_ref: String,
    pub entity_kind: String,
    pub current_generation: u64,
    pub probe_results: Vec<LifecycleProbe>,
    pub prior_restart_attempts: u64,
    pub backoff_profile: Option<BackoffProfile>,
    pub authority_refs: Vec<String>,
    pub resource_budget_refs: Vec<String>,
}

/// Restart decision — pass, deny, or defer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestartDecision {
    pub decision: String,
    pub attempt_number: u64,
    pub diagnostics: Vec<String>,
    pub status_condition_refs: Vec<String>,
}

/// Evaluate a restart decision with bounded backoff.
///
/// Restart decisions require explicit policy, authority, and probe evidence. Unbounded restart
/// loops deny.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn evaluate_restart_decision(input: &RestartDecisionInput) -> Result<RestartDecision> {
    require_ref(&input.entity_ref, molten_preserves_core::view::FieldLabel("entity ref"))?;
    validate_non_empty(&input.entity_kind, molten_preserves_core::view::FieldLabel("entity kind"))?;
    if input.current_generation == 0 {
        return Err(denial("current generation must be at least 1"));
    }
    if input.authority_refs.is_empty() {
        return Ok(denied_restart(input, "missing restart authority evidence".to_string()));
    }
    let Some(profile) = &input.backoff_profile else {
        return Ok(denied_restart(input, "unnamed backoff profile — restart must use a named profile".to_string()));
    };
    validate_backoff_profile(profile)?;
    if input.prior_restart_attempts >= profile.max_attempts {
        return Ok(denied_restart(
            input,
            format!("restart budget exhausted: {} of {} attempts", input.prior_restart_attempts, profile.max_attempts,),
        ));
    }
    let has_liveness_failure =
        input.probe_results.iter().any(|probe| probe.kind == ProbeKind::Liveness && !probe.success);
    if !has_liveness_failure && input.prior_restart_attempts > 0 {
        return Ok(denied_restart(input, "restart requested without liveness probe evidence".to_string()));
    }
    debug_assert!(input.current_generation > 0);
    debug_assert!(input.prior_restart_attempts < profile.max_attempts);
    Ok(RestartDecision {
        decision: "pass".to_string(),
        attempt_number: input.prior_restart_attempts.saturating_add(1),
        diagnostics: Vec::new(),
        status_condition_refs: vec!["restarting".to_string()],
    })
}

fn validate_backoff_profile(profile: &BackoffProfile) -> Result<()> {
    validate_non_empty(&profile.name, molten_preserves_core::view::FieldLabel("backoff profile name"))?;
    if profile.max_attempts == 0 {
        return Err(denial("backoff profile max_attempts must be at least 1"));
    }
    if profile.max_attempts > MAX_RESTART_ATTEMPTS {
        return Err(denial(format!(
            "backoff profile max_attempts {} exceeds maximum {MAX_RESTART_ATTEMPTS}",
            profile.max_attempts,
        )));
    }
    Ok(())
}

fn denied_restart(input: &RestartDecisionInput, diagnostic: String) -> RestartDecision {
    RestartDecision {
        decision: "deny".to_string(),
        attempt_number: input.prior_restart_attempts,
        diagnostics: vec![diagnostic],
        status_condition_refs: Vec::new(),
    }
}
