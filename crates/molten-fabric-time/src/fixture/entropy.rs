use super::*;
pub(in super::super) const DETERMINISTIC_ENTROPY_DRAWS: [EntropyRequest; 2] = [
    EntropyRequest::Bytes {
        count: ENTROPY_BYTE_COUNT,
    },
    EntropyRequest::BoundedChoice {
        upper_exclusive: ENTROPY_CHOICE_BOUND,
    },
];

/// The fixture's admitted deterministic entropy stream request and the evidence its draws record.
pub(in super::super) fn deterministic_entropy_events(
    profile: &Profile,
) -> molten_node_host::error::Result<(EntropyStreamRequest, Vec<Event>)> {
    let request = entropy_stream_request(&profile.profile, EntropyStreamSpec {
        stream_id: "simulation-stream",
        purpose: "scheduler-choice",
        mode: EntropyMode::DeterministicSimulation,
        explicit_simulation_seed: Some(ENTROPY_SEED),
    });
    let mut stream = open_entropy_stream(&profile.profile, FIXTURE_GENERATION, &request)
        .map_err(|error| core_error("open deterministic entropy stream", error))?;
    let mut recorded = Vec::with_capacity(DETERMINISTIC_ENTROPY_DRAWS.len());
    for draw in DETERMINISTIC_ENTROPY_DRAWS {
        let transition = draw_deterministic_entropy(&profile.profile, FIXTURE_GENERATION, &stream, draw)
            .map_err(|error| core_error("draw deterministic entropy", error))?;
        recorded.push(entropy_event(&entropy_evidence_metadata(&stream, &transition))?);
        stream = transition.next;
    }
    Ok((request, recorded))
}

/// Records deterministic entropy evidence only after it replays against the admitted stream.
pub(super) fn run_deterministic_entropy_scenario(
    profile: &Profile,
    events: &mut impl molten_preserves_core::bounded::VecSink<Event>,
    counters: &mut ScenarioCounters,
) -> molten_node_host::error::Result<()> {
    let (stream, recorded) = deterministic_entropy_events(profile)?;
    replay_fixture_entropy(profile, FixtureEntropyInput {
        stream,
        draws: &DETERMINISTIC_ENTROPY_DRAWS,
        recorded: &recorded,
    })
    .map_err(|error| core_error("replay deterministic entropy evidence", error))?;
    for event in recorded {
        events.push_item(event);
        counters.entropy_events = checked_increment(counters.entropy_events, "entropy event count")?;
    }
    Ok(())
}

pub(super) fn run_production_entropy_scenario(
    profile: &Profile,
    events: &mut impl molten_preserves_core::bounded::VecSink<Event>,
) -> molten_node_host::error::Result<String> {
    let stream = open_entropy_stream(
        &profile.profile,
        FIXTURE_GENERATION,
        &entropy_stream_request(&profile.profile, EntropyStreamSpec {
            stream_id: "production-stream",
            purpose: "session-token",
            mode: EntropyMode::ProductionCryptographic,
            explicit_simulation_seed: None,
        }),
    )
    .map_err(|error| core_error("open production entropy stream", error))?;
    let mut adapter = ProductionEntropyAdapter::new(OperatingSystemEntropySource);
    let (_, metadata) = adapter.draw(&profile.profile, FIXTURE_GENERATION, &stream, EntropyRequest::Bytes {
        count: ENTROPY_BYTE_COUNT,
    })?;
    events.push_item(entropy_event(&metadata)?);
    Ok(adapter.source_id().to_string())
}

pub(super) fn run_deadline_lease_scenario(
    profile: &Profile,
    events: &mut impl molten_preserves_core::bounded::VecSink<Event>,
    counters: &mut ScenarioCounters,
) -> molten_node_host::error::Result<()> {
    let target = virtual_value(&profile.profile, DEADLINE_TARGET);
    let deadline = Deadline {
        profile_ref: profile.profile.profile_ref.clone(),
        subject_id: "fixture-deadline".to_string(),
        generation: FIXTURE_GENERATION,
        target,
        uncertainty_ticks: 1,
    };
    let decision = evaluate_deadline(
        &profile.profile,
        FIXTURE_GENERATION,
        &deadline,
        &virtual_value(&profile.profile, DEADLINE_OBSERVATION),
    )
    .map_err(|error| core_error("evaluate fixture deadline", error))?;
    events.push_item(deadline_event(&profile.profile_ref, &decision)?);
    counters.deadline_lease_events = checked_increment(counters.deadline_lease_events, "deadline/lease event count")?;

    events.extend_items(retry_events(
        profile,
        &virtual_value(&profile.profile, DEADLINE_OBSERVATION),
        1,
        RetryPolicy {
            maximum_attempts: RETRY_ATTEMPTS,
            base_backoff_ticks: RETRY_BASE,
            maximum_backoff_ticks: RETRY_MAXIMUM,
            backoff: RetryBackoff::Exponential,
            jitter: RetryJitter::Bounded {
                maximum_ticks: RETRY_JITTER,
            },
        },
        Some(RETRY_JITTER),
    )?);
    counters.deadline_lease_events = checked_increment(counters.deadline_lease_events, "deadline/lease event count")?;
    counters.deadline_lease_events = checked_increment(counters.deadline_lease_events, "deadline/lease event count")?;

    let lease = evaluate_lease(&profile.profile, FIXTURE_GENERATION, &LeaseRequest {
        lease_id: "fixture-lease".to_string(),
        owner_id: "fixture-owner".to_string(),
        generation: FIXTURE_GENERATION,
        now: virtual_value(&profile.profile, DEADLINE_OBSERVATION),
        expires_at: virtual_value(&profile.profile, LEASE_EXPIRY),
        uncertainty_ticks: 0,
        consistency: LeaseConsistency::FencedExclusive,
        action: LeaseAction::AcquireExclusive,
        fencing_token: Some(FENCING_TOKEN),
        previous_fencing_token: Some(PREVIOUS_FENCING_TOKEN),
    })
    .map_err(|error| core_error("evaluate fixture lease", error))?;
    events.push_item(lease_event(&profile.profile_ref, &lease)?);
    counters.deadline_lease_events = checked_increment(counters.deadline_lease_events, "deadline/lease event count")?;
    Ok(())
}

pub(super) const RETRY_EVENT_COUNT: usize = 2;

// r[impl molten.audit_f12.compatibility]
// r[impl molten.audit_f12.validation]
pub(in super::super) fn retry_events(
    profile: &Profile,
    now: &TimeValue,
    attempt: u64,
    policy: RetryPolicy,
    jitter: Option<u64>,
) -> molten_node_host::error::Result<[Event; RETRY_EVENT_COUNT]> {
    let retry = plan_retry(&profile.profile, RetryInput {
        active_generation: FIXTURE_GENERATION,
        subject_id: "fixture-retry",
        generation: FIXTURE_GENERATION,
        now,
        attempt,
        policy,
        entropy_jitter_ticks: jitter,
    })
    .map_err(|error| core_error("plan fixture retry", error))?;
    let deadline = named_event(EventHeader {
        profile_ref: &profile.profile_ref,
        kind: EventKind::Deadline,
        generation: FIXTURE_GENERATION,
        subject: "fixture-retry",
        action: "retry-planned",
        ticks: retry.deadline.target.ticks(),
    })?;
    let delay = named_event(EventHeader {
        profile_ref: &profile.profile_ref,
        kind: EventKind::Deadline,
        generation: FIXTURE_GENERATION,
        subject: "fixture-retry",
        action: "retry-delay",
        ticks: retry.delay.ticks,
    })?;
    Ok([deadline, delay])
}

pub(super) fn run_clock_partition_faults(
    profile: &Profile,
    clock: &mut VirtualClockAdapter,
    events: &mut impl molten_preserves_core::bounded::VecSink<Event>,
    counters: &mut ScenarioCounters,
) -> molten_node_host::error::Result<()> {
    let previous = clock.observe_wall()?;
    let backward = Fault::BackwardWallJump { ticks: WALL_JUMP_FAULT };
    if !apply_clock_fault(clock, &backward)? {
        return Err(molten_node_host::error::Failure::invalid_harness("backward clock fault was not applied"));
    }
    clock.advance(1)?;
    let observed = clock.observe_wall()?;
    let anomaly = classify_wall_clock_observation(&previous, &observed, WallClockAnomalyPolicy {
        max_forward_jump_nanos: PROFILE_MAX_TICKS,
        max_uncertainty_nanos: PROFILE_MAX_TICKS,
    })
    .map_err(|error| core_error("classify injected wall jump", error))?;
    events.push_item(clock_anomaly_event(&profile.profile_ref, FIXTURE_GENERATION, &anomaly)?);
    events.push_item(named_event(EventHeader {
        profile_ref: &profile.profile_ref,
        kind: EventKind::Fault,
        generation: FIXTURE_GENERATION,
        subject: "wall-clock",
        action: "backward-jump-injected",
        ticks: WALL_JUMP_FAULT,
    })?);
    counters.fault_events = checked_increment(counters.fault_events, "fault event count")?;

    run_partition_fault(profile, clock, events, counters)
}

/// Injects a partition window and requires a deadline coupled to it to be indeterminate while it
/// lasts.
pub(super) fn run_partition_fault(
    profile: &Profile,
    clock: &mut VirtualClockAdapter,
    events: &mut impl molten_preserves_core::bounded::VecSink<Event>,
    counters: &mut ScenarioCounters,
) -> molten_node_host::error::Result<()> {
    let partition_until = clock
        .now_ticks()?
        .checked_add(TIMER_PERIOD)
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("partition deadline overflow"))?;
    let partition = Fault::PartitionWindow {
        until_ticks: partition_until,
    };
    let partition_deadline_ticks = partition_until
        .checked_add(TIMER_PERIOD)
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("partition-coupled deadline overflow"))?;
    let partition_decision = evaluate_deadline_with_fault(
        &profile.profile,
        FIXTURE_GENERATION,
        &Deadline {
            profile_ref: profile.profile.profile_ref.clone(),
            subject_id: "partition-coupled-deadline".to_string(),
            generation: FIXTURE_GENERATION,
            target: virtual_value(&profile.profile, partition_deadline_ticks),
            uncertainty_ticks: 0,
        },
        &virtual_value(&profile.profile, clock.now_ticks()?),
        Some(&partition),
    )?;
    if !matches!(partition_decision, FaultedDeadlineDecision::PartitionIndeterminate { .. }) {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "partition fault did not make the coupled deadline indeterminate",
        ));
    }
    events.push_item(named_event(EventHeader {
        profile_ref: &profile.profile_ref,
        kind: EventKind::Fault,
        generation: FIXTURE_GENERATION,
        subject: "partition-window",
        action: "deadline-indeterminate",
        ticks: partition_until,
    })?);
    events.push_item(named_event(EventHeader {
        profile_ref: &profile.profile_ref,
        kind: EventKind::Deadline,
        generation: FIXTURE_GENERATION,
        subject: "partition-coupled-deadline",
        action: "indeterminate-during-partition",
        ticks: partition_deadline_ticks,
    })?);
    counters.fault_events = checked_increment(counters.fault_events, "fault event count")?;
    counters.deadline_lease_events = checked_increment(counters.deadline_lease_events, "deadline/lease event count")?;
    Ok(())
}

pub(super) fn profile(spec: ProfileSeedSpec<'_>) -> TimeProfileDescriptor {
    let replay = match spec.kind {
        TimeProfileKind::Live => SchedulerReplayPolicy::RecordedChoiceRequired,
        TimeProfileKind::DeterministicSimulation => SchedulerReplayPolicy::Deterministic,
    };
    TimeProfileDescriptor {
        schema: FABRIC_TIME_PROFILE_SCHEMA.to_string(),
        profile_id: spec.profile_id.to_string(),
        profile_ref: spec.profile_ref.to_string(),
        kind: spec.kind,
        supported_domains: REQUIRED_TIME_DOMAINS.to_vec(),
        max_span_ticks: PROFILE_MAX_TICKS,
        max_uncertainty_ticks: PROFILE_MAX_TICKS,
        max_timers: PROFILE_MAX_TIMERS,
        max_runnables: PROFILE_MAX_RUNNABLES,
        max_entropy_request_bytes: PROFILE_MAX_ENTROPY_REQUEST,
        max_entropy_total_bytes: PROFILE_MAX_ENTROPY_TOTAL,
        max_scheduler_concurrency: PROFILE_MAX_CONCURRENCY,
        max_scheduler_queue_depth: PROFILE_MAX_QUEUE,
        fairness_bound_turns: spec.fairness_bound_turns,
        scheduler_policy: SchedulerPolicy {
            ordering: SchedulerOrdering::PriorityThenFifo,
            replay,
            overload: SchedulerOverloadPolicy::Reject,
        },
        evidence_mode: TimeEvidenceMode::SelectedSemanticBoundaries,
        non_claims: REQUIRED_TIME_NON_CLAIMS.to_vec(),
    }
}
