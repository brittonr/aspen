use super::*;

#[derive(Clone, Copy)]
pub(super) struct InitialTicks {
    pub(super) live_ticks: u64,
    pub(super) sim_ticks: u64,
}

pub(super) fn build_initial_events(
    live_profile: &Profile,
    simulation_profile: &Profile,
    live_wall_decision: &WallClockAnomalyDecision,
    ticks: InitialTicks,
) -> molten_node_host::error::Result<(Event, Event, Vec<Event>)> {
    let (live_ref, sim_ref) = (&live_profile.profile_ref, &simulation_profile.profile_ref);
    let ev = |profile_ref, subject, action, ticks| {
        conformance_event(ConformanceEventSpec {
            profile_ref,
            subject,
            action,
            ticks,
        })
    };
    let live_initial = ev(live_ref, "live-run-state", "initialized", ticks.live_ticks)?;
    let simulation_initial = ev(sim_ref, "simulation-run-state", "initialized", ticks.sim_ticks)?;
    let mut events = vec![
        live_initial.clone(),
        simulation_initial.clone(),
        ev(live_ref, "live-adapter", "passed", ticks.live_ticks)?,
        ev(sim_ref, "simulation-adapter", "passed", ticks.sim_ticks)?,
        clock_anomaly_event(live_ref, FIXTURE_GENERATION, live_wall_decision)?,
        run_live_scheduler_scenario(live_profile)?,
    ];
    events.extend(live_scheduler_retention_events(live_profile)?);
    events.extend(scheduler_retention_events(simulation_profile)?);
    debug_assert_eq!(live_initial.profile_ref, *live_ref);
    debug_assert_eq!(simulation_initial.profile_ref, *sim_ref);
    Ok((live_initial, simulation_initial, events))
}

pub(super) fn profile(spec: ProfileSeedSpec<'_>) -> TimeProfileDescriptor {
    debug_assert!(!spec.profile_id.is_empty());
    debug_assert!(!spec.profile_ref.is_empty());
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

pub(super) fn live_scheduler_wake(
    owner: &mut SchedulerRuntime<ThreadSchedulerWakeAdapter>,
    key: RunnableKey,
) -> molten_node_host::error::Result<SchedulerTransition> {
    const CHANNEL_CAPACITY: usize = 1;
    const OBSERVATION_TIMEOUT_SECONDS: u64 = 5;
    let (sender, receiver) = std::sync::mpsc::sync_channel(CHANNEL_CAPACITY);
    let parked = std::thread::spawn(move || {
        std::thread::park();
        sender.send(())
    });
    let registration = owner.effects_mut().register(key.clone(), parked.thread().clone());
    let is_registered = registration.is_ok();
    let result = registration.map_err(SchedulerRuntimeError::Admission).and_then(|()| {
        owner.command(SchedulerCommand::Wake {
            key: key.clone(),
            priority: 0,
        })
    });
    if !matches!(result, Ok(SchedulerAction::Woken)) {
        parked.thread().unpark();
    }
    let observed = receiver.recv_timeout(std::time::Duration::from_secs(OBSERVATION_TIMEOUT_SECONDS));
    if observed.is_err() {
        parked.thread().unpark();
    }
    let joined = parked.join();
    let is_unregistered = !is_registered || owner.effects_mut().unregister(&key);
    joined
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("retention wake target panicked"))?
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("retention wake receiver disconnected"))?;
    let action = result?;
    observed
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("retention wake receiver did not finish"))?;
    if !is_unregistered {
        return Err(molten_node_host::error::Failure::invalid_harness("retention wake target was not registered"));
    }
    debug_assert!(is_unregistered);
    debug_assert!(!key.runnable_id.is_empty());
    Ok(scheduler_snapshot(owner, key, action))
}
