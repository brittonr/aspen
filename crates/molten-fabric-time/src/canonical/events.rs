mod report;

pub use self::report::*;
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
    debug_assert_eq!(metadata.replay_class, expected_replay);
    debug_assert!(!metadata.capability_ref.is_empty());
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
