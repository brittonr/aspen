//! Replay smoke gates: a fresh run, its replay and a fresh rerun agree on report, final state,
//! effect log and (unless declared variant) trace.

use crate::denial::*;
use crate::hardening::model::*;
use crate::hardening::vocabulary::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const REPLAY_ROLES: [&str; 3] = ["fresh", "replay", "fresh-rerun"];

// r[impl molten.testing.replay_smoke.all_evidence_suites]
// r[impl molten.testing.replay_smoke.fresh_rerun]
// r[impl molten.testing.replay_smoke.non_replayable_excluded]
pub fn build_replay_smoke_gate(input: &ReplaySmokeInput) -> Result<ReplaySmokeGate> {
    validate_text(molten_preserves_core::view::FieldLabel("replay smoke suite id"), &input.suite_id)?;
    if !matches!(
        input.eligibility.as_str(),
        "deterministic" | "exploratory" | "live-only" | "vm-unavailable" | "diagnostic-only"
    ) {
        return Err(KernelError::invalid(format!("unsupported replay eligibility {}", input.eligibility)));
    }
    ensure_bound(input.runs.len(), "replay smoke runs")?;
    for variance in &input.variance {
        if !matches!(
            variance.as_str(),
            "temporary-root" | "runtime-path" | "store-path" | "diagnostic-log" | "rendered-output" | "trace-ref"
        ) {
            return Err(KernelError::invalid(format!("unsupported replay variance {variance}")));
        }
    }
    for caveat in &input.diagnostic_caveats {
        validate_text(molten_preserves_core::view::FieldLabel("replay smoke caveat"), caveat)?;
    }
    let mut diagnostics = if input.eligibility == "deterministic" {
        replay_deterministic_diagnostics(input)?
    } else if input.diagnostic_caveats.is_empty() {
        vec!["non-replayable-without-diagnostic".to_owned()]
    } else {
        Vec::new()
    };
    diagnostics.sort();
    diagnostics.dedup();
    let decision = decision_for(&diagnostics);
    let value = crate::hardening::encode::replay_smoke_value(input, decision, &diagnostics)?;
    debug_assert!(!input.suite_id.trim().is_empty());
    debug_assert_eq!(decision == DECISION_PASS, diagnostics.is_empty());
    Ok(ReplaySmokeGate {
        decision: decision.to_owned(),
        diagnostics,
        gate_ref: molten_preserves_core::build::canonical_hash(&value),
        value,
    })
}

fn replay_deterministic_diagnostics(input: &ReplaySmokeInput) -> Result<Vec<String>> {
    let mut roles = alloc::collections::BTreeMap::new();
    let mut diagnostics = Vec::with_capacity(input.runs.len());
    for run in &input.runs {
        validate_replay_run(run)?;
        if roles.insert(run.role.as_str(), run).is_some() {
            diagnostics.push(format!("duplicate-replay-role:{}", run.role));
        }
    }
    for role in REPLAY_ROLES {
        if !roles.contains_key(role) {
            diagnostics.push(format!("missing-replay-role:{role}"));
        }
    }
    let Some(fresh) = roles.get("fresh") else {
        return Ok(diagnostics);
    };
    let is_trace_variant = input.variance.iter().any(|item| item == "trace-ref");
    for role in ["replay", "fresh-rerun"] {
        if let Some(run) = roles.get(role) {
            diagnostics.extend(run_divergences(fresh, run, role, is_trace_variant));
        }
    }
    if fresh.effect_log_ref == molten_preserves_core::build::content_ref_from_bytes(b"missing") {
        diagnostics.push("missing-effect-log".to_owned());
    }
    debug_assert!(roles.contains_key("fresh"));
    debug_assert!(roles.len() <= input.runs.len());
    Ok(diagnostics)
}

fn run_divergences(
    fresh: &ReplaySmokeRunInput,
    run: &ReplaySmokeRunInput,
    role: &str,
    is_trace_variant: bool,
) -> Vec<String> {
    let found = [
        (run.report_ref != fresh.report_ref, "report-ref-mismatch"),
        (run.final_state_ref != fresh.final_state_ref, "final-state-ref-mismatch"),
        (run.effect_log_ref != fresh.effect_log_ref, "effect-log-ref-mismatch"),
        (run.trace_ref != fresh.trace_ref && !is_trace_variant, "trace-ref-mismatch"),
    ];
    found
        .iter()
        .filter(|(is_found, _)| *is_found)
        .map(|(_, kind)| format!("{kind}:{role}"))
        .chain(run.diagnostics.iter().map(|diagnostic| format!("run-diagnostic:{role}:{diagnostic}")))
        .collect()
}

fn validate_replay_run(run: &ReplaySmokeRunInput) -> Result<()> {
    if !REPLAY_ROLES.contains(&run.role.as_str()) {
        return Err(KernelError::invalid(format!("unsupported replay smoke role {}", run.role)));
    }
    validate_ref(&run.report_ref, molten_preserves_core::view::FieldLabel("replay report"))?;
    validate_ref(&run.final_state_ref, molten_preserves_core::view::FieldLabel("replay final state"))?;
    validate_ref(&run.effect_log_ref, molten_preserves_core::view::FieldLabel("replay effect log"))?;
    validate_ref(&run.trace_ref, molten_preserves_core::view::FieldLabel("replay trace"))?;
    run.diagnostics.iter().try_for_each(|diagnostic| {
        validate_text(molten_preserves_core::view::FieldLabel("replay run diagnostic"), diagnostic)
    })
}
