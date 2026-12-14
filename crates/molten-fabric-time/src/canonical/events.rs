use super::*;

// r[impl molten.fabric_time.scheduler]
pub fn scheduler_transition(
    profile_ref: &str,
    transition: &super::SchedulerTransition,
) -> molten_node_host::error::Result<Event> {
    event(
        EventHeader {
            profile_ref,
            kind: EventKind::Scheduler,
            generation: transition.runnable.generation,
            subject: &transition.runnable.runnable_id,
            action: scheduler_action(transition.action),
            ticks: 0,
        },
        vec![
            field("occurrence", runnable_key_value(&transition.runnable)?),
            field("scheduler-state", scheduler_state_value(&transition.next)?),
        ],
        &["generation-fenced", "queue-bounded", "wake-transition-checked"],
    )
}

pub fn scheduler_selection(
    profile_ref: &str,
    selection: &super::SchedulerSelection,
) -> molten_node_host::error::Result<Event> {
    event(
        EventHeader {
            profile_ref,
            kind: EventKind::Scheduler,
            generation: selection.selected.generation,
            subject: &selection.selected.runnable_id,
            action: "selected",
            ticks: selection.choice_sequence,
        },
        vec![
            field("occurrence", runnable_key_value(&selection.selected)?),
            field("scheduler-state", scheduler_state_value(&selection.next)?),
            field("eligible-count", molten_preserves_shell::u64_value(selection.eligible_count)),
        ],
        &["choice-recorded", "replay-choice-checked", "concurrency-bounded"],
    )
}

// r[impl molten.audit_f11.retention]
pub fn scheduler_cleanup(
    profile_ref: &str,
    state: &super::SchedulerState,
    generation: u64,
) -> molten_node_host::error::Result<Event> {
    event(
        EventHeader {
            profile_ref,
            kind: EventKind::Scheduler,
            generation: state.generation,
            subject: "scheduler-generation",
            action: "generation-cleanup",
            ticks: state.next_terminal_sequence,
        },
        vec![
            field("cleaned-generation", molten_preserves_shell::u64_value(generation)),
            field("scheduler-state", scheduler_state_value(state)?),
        ],
        &[
            "generation-fenced",
            "terminal-retention-bounded",
            "actual-post-cleanup-state",
        ],
    )
}

// Entropy output bytes are intentionally absent. Only purpose, capability, bounds,
// stream position, mode, and generation are evidence-bearing.
// r[impl molten.fabric_time.entropy]
// r[impl molten.fabric_time.entropy_capability_evidence]
pub fn entropy_event(metadata: &super::EntropyEvidenceMetadata) -> molten_node_host::error::Result<Event> {
    molten_preserves_shell::validate_content_ref(&metadata.capability_ref)?;
    let expected_replay = match metadata.mode {
        super::EntropyMode::DeterministicSimulation => super::EntropyReplayClass::RecomputeFromExplicitSeed,
        super::EntropyMode::ProductionCryptographic => super::EntropyReplayClass::SecretInputRequired,
    };
    if metadata.replay_class != expected_replay {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "entropy evidence mode and replay class mismatch",
        ));
    }
    match metadata.mode {
        super::EntropyMode::DeterministicSimulation => {
            let input_ref = metadata.deterministic_input_ref.as_deref().ok_or_else(|| {
                molten_node_host::error::Failure::invalid_harness(
                    "deterministic entropy evidence requires an input ref",
                )
            })?;
            molten_preserves_shell::validate_content_ref(input_ref)?;
        }
        super::EntropyMode::ProductionCryptographic if metadata.deterministic_input_ref.is_some() => {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "production entropy evidence must not contain a deterministic input ref",
            ));
        }
        super::EntropyMode::ProductionCryptographic => {}
    }
    event(
        EventHeader {
            profile_ref: &metadata.profile_ref,
            kind: EventKind::Entropy,
            generation: metadata.generation,
            subject: &metadata.stream_id,
            action: metadata.mode.as_str(),
            ticks: metadata.end_position_bytes,
        },
        vec![
            field("purpose", molten_preserves_shell::string(&metadata.purpose)),
            field("capability-ref", molten_preserves_shell::string(&metadata.capability_ref)),
            field("start-position-bytes", molten_preserves_shell::u64_value(metadata.start_position_bytes)),
            field("request-bytes", molten_preserves_shell::u64_value(metadata.request_bytes)),
            field("replay-class", molten_preserves_shell::string(metadata.replay_class.as_str())),
            field("deterministic-input-ref", optional_string(metadata.deterministic_input_ref.as_deref())),
        ],
        &[
            "purpose-bound",
            "capability-bound",
            "generation-fenced",
            "secret-output-omitted",
        ],
    )
}

// r[impl molten.fabric_time.deadline_lease]
pub fn deadline_event(profile_ref: &str, decision: &super::DeadlineDecision) -> molten_node_host::error::Result<Event> {
    event(
        EventHeader {
            profile_ref,
            kind: EventKind::Deadline,
            generation: decision.generation,
            subject: &decision.subject_id,
            action: deadline_status(decision.status),
            ticks: decision.observed_ticks,
        },
        vec![
            field("domain", molten_preserves_shell::string(decision.domain.as_str())),
            field("target-ticks", molten_preserves_shell::u64_value(decision.target_ticks)),
            field("uncertainty-ticks", molten_preserves_shell::u64_value(decision.uncertainty_ticks)),
        ],
        &["domain-checked", "uncertainty-explicit", "local-decision-only"],
    )
}

pub fn lease_event(profile_ref: &str, decision: &super::LeaseDecision) -> molten_node_host::error::Result<Event> {
    event(
        EventHeader {
            profile_ref,
            kind: EventKind::Lease,
            generation: decision.generation,
            subject: &decision.lease_id,
            action: lease_decision(decision.kind),
            ticks: 0,
        },
        vec![
            field("owner-id", molten_preserves_shell::string(&decision.owner_id)),
            field("fencing-token", optional_u64(decision.fencing_token)),
        ],
        &[
            "generation-fenced",
            "fencing-explicit",
            "no-distributed-exclusivity-claim",
        ],
    )
}

pub fn clock_anomaly_event(
    profile_ref: &str,
    generation: u64,
    decision: &super::WallClockAnomalyDecision,
) -> molten_node_host::error::Result<Event> {
    event(
        EventHeader {
            profile_ref,
            kind: EventKind::ClockAnomaly,
            generation,
            subject: "wall-clock",
            action: clock_anomaly(decision.kind),
            ticks: decision.observed_unix_nanos,
        },
        vec![
            field("previous-unix-nanos", molten_preserves_shell::u64_value(decision.previous_unix_nanos)),
            field("delta-nanos", molten_preserves_shell::u64_value(decision.delta_nanos)),
        ],
        &["wall-clock-untrusted", "anomaly-classified", "no-global-time-claim"],
    )
}

/// The identity of one canonical fabric-time event: profile, kind, generation, subject, action, and
/// tick.
#[derive(Clone, Copy)]
pub struct EventHeader<'a> {
    pub profile_ref: &'a str,
    pub kind: EventKind,
    pub generation: u64,
    pub subject: &'a str,
    pub action: &'a str,
    pub ticks: u64,
}

/// A detail-free event. Entropy evidence must bind its capability, so it is built only by
/// `entropy_event`.
pub fn named_event(header: EventHeader<'_>) -> molten_node_host::error::Result<Event> {
    if header.kind == EventKind::Entropy {
        return Err(molten_node_host::error::Failure::invalid_harness("entropy events require entropy_event metadata"));
    }
    event(header, Vec::new(), &["explicit-input", "generation-bound", "bounded-evidence"])
}

// r[impl molten.fabric_time.evidence]
// r[impl molten.fabric_time.non_claims]
pub fn run(report: RunReport) -> molten_node_host::error::Result<Run> {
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
    if report.non_claims != super::REQUIRED_TIME_NON_CLAIMS {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "fabric time run must preserve the complete canonical non-claim set",
        ));
    }
    let value = molten_preserves_shell::record(FABRIC_TIME_RUN_RECORD, vec![
        molten_preserves_shell::string(super::FABRIC_TIME_RUN_REPORT_SCHEMA),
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
        field("live-clock-observed", molten_preserves_shell::bool_value(report.live_clock_observed)),
        field("shared-conformance-passed", molten_preserves_shell::bool_value(report.shared_conformance_passed)),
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
