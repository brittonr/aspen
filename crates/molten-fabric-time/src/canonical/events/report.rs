//! Canonical run report and readback model.

use super::super::*;

fn validate_run_input(report: &RunReport) -> molten_node_host::error::Result<()> {
    if report.generation == 0 {
        return Err(molten_node_host::error::Failure::invalid_harness("fabric time run generation must be non-zero"));
    }
    if !matches!(report.profile_kind.as_str(), "live" | "deterministic-simulation" | "both") {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "unsupported fabric-time profile kind: {}",
            report.profile_kind
        )));
    }
    for content_ref in [
        &report.profile_ref,
        &report.initial_state_ref,
        &report.scheduler_trace_ref,
        &report.entropy_trace_ref,
        &report.fault_plan_ref,
        &report.terminal_outcome_ref,
    ]
    .into_iter()
    .chain(report.evidence_refs.iter())
    {
        molten_preserves_shell::validate_content_ref(content_ref)?;
    }
    if report.evidence_refs.len() > MAX_RUN_EVIDENCE_REFS {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "fabric time run evidence count {} exceeds {}",
            report.evidence_refs.len(),
            MAX_RUN_EVIDENCE_REFS
        )));
    }
    if report.non_claims != super::super::REQUIRED_TIME_NON_CLAIMS {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "fabric time run must preserve the complete canonical non-claim set",
        ));
    }
    debug_assert!(report.generation > 0);
    debug_assert!(report.evidence_refs.len() <= MAX_RUN_EVIDENCE_REFS);
    Ok(())
}

// r[impl molten.fabric_time.evidence]
// r[impl molten.fabric_time.non_claims]
pub fn run(report: RunReport) -> molten_node_host::error::Result<Run> {
    validate_run_input(&report)?;
    let value = molten_preserves_shell::record(FABRIC_TIME_RUN_RECORD, vec![
        molten_preserves_shell::string(super::super::FABRIC_TIME_RUN_REPORT_SCHEMA),
        field("profile-ref", molten_preserves_shell::string(&report.profile_ref)),
        field("profile-kind", molten_preserves_shell::string(&report.profile_kind)),
        field("generation", molten_preserves_shell::u64_value(report.generation)),
        field("initial-state-ref", molten_preserves_shell::string(&report.initial_state_ref)),
        field("scheduler-trace-ref", molten_preserves_shell::string(&report.scheduler_trace_ref)),
        field("entropy-trace-ref", molten_preserves_shell::string(&report.entropy_trace_ref)),
        field("fault-plan-ref", molten_preserves_shell::string(&report.fault_plan_ref)),
        field("terminal-outcome-ref", molten_preserves_shell::string(&report.terminal_outcome_ref)),
        field("final-time-ticks", molten_preserves_shell::u64_value(report.final_time_ticks)),
        field("timer-events", molten_preserves_shell::u64_value(report.timer_events)),
        field("scheduler-events", molten_preserves_shell::u64_value(report.scheduler_events)),
        field("entropy-events", molten_preserves_shell::u64_value(report.entropy_events)),
        field("deadline-lease-events", molten_preserves_shell::u64_value(report.deadline_lease_events)),
        field("fault-events", molten_preserves_shell::u64_value(report.fault_events)),
        field(
            "live-clock-observed",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(report.live_clock_observed)),
        ),
        field(
            "shared-conformance-passed",
            molten_preserves_shell::bool_value(molten_preserves_shell::BooleanAtom::from(
                report.shared_conformance_passed,
            )),
        ),
        field("evidence-refs", strings_value(report.evidence_refs.iter().map(String::as_str))),
        field("non-claims", strings_value(report.non_claims.iter().map(|claim| claim.as_str()))),
        checks(&[
            "time-domains-not-interchangeable",
            "timer-and-scheduler-generation-fenced",
            "entropy-purpose-bound-and-secret-free",
            "deadline-and-lease-claims-local",
            "live-and-simulation-profiles-distinct",
        ]),
    ]);
    let report_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!report_ref.is_empty());
    debug_assert_eq!(report.non_claims, super::super::REQUIRED_TIME_NON_CLAIMS);
    Ok(Run {
        report_ref,
        report,
        value,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunReadback {
    pub profile_ref: String,
    pub profile_kind: String,
    pub generation: u64,
    pub initial_state_ref: String,
    pub scheduler_trace_ref: String,
    pub entropy_trace_ref: String,
    pub fault_plan_ref: String,
    pub terminal_outcome_ref: String,
    pub final_time_ticks: u64,
    pub timer_events: u64,
    pub scheduler_events: u64,
    pub entropy_events: u64,
    pub deadline_lease_events: u64,
    pub fault_events: u64,
    pub live_clock_observed: bool,
    pub shared_conformance_passed: bool,
    pub report_ref: String,
}
