use super::*;

pub(super) fn validate_ports(live: &Profile, simulation: &Profile) -> molten_node_host::error::Result<Vec<String>> {
    let mut refs = Vec::new();
    for profile in [live, simulation] {
        let descriptors = port_descriptors(profile);
        molten_transport_fabric::fabric::build_fabric_port_registry(&descriptors)
            .map_err(|issues| core_error("validate fixture time ports", issues))?;
        refs.reserve(descriptors.len());
        for descriptor in &descriptors {
            let (descriptor_ref, _) = molten_transport_fabric::fabric::canonical_port_descriptor(descriptor)?;
            refs.push(descriptor_ref);
        }
    }
    Ok(refs)
}

pub(super) fn ensure_shared_conformance(
    live: &AdapterConformanceObservation,
    simulation: &AdapterConformanceObservation,
) -> molten_node_host::error::Result<()> {
    let is_timer_matched = live.timer_action == simulation.timer_action
        && live.delivery_count == simulation.delivery_count
        && live.stale_generation_discarded == simulation.stale_generation_discarded;
    let is_cancellation_matched = live.cancellation_prevented_delivery == simulation.cancellation_prevented_delivery
        && live.scheduler_selected == simulation.scheduler_selected
        && live.scheduler_cancellation_recorded == simulation.scheduler_cancellation_recorded;
    let is_entropy_matched = live.entropy_bound_rejected == simulation.entropy_bound_rejected;
    if !is_timer_matched || !is_cancellation_matched || !is_entropy_matched {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "live and simulation adapters diverged: live={live:?} simulation={simulation:?}"
        )));
    }
    Ok(())
}

pub(super) fn timer_request(
    profile: &AdmittedTimeProfile,
    sequence: u64,
    kind: TimerKind,
    overload: TimerOverloadPolicy,
) -> TimerScheduleRequest {
    TimerScheduleRequest {
        profile_ref: profile.profile_ref.clone(),
        key: TimerKey {
            service_id: FIXTURE_SERVICE_ID.to_string(),
            generation: FIXTURE_GENERATION,
            sequence,
        },
        domain: TimeDomain::Virtual,
        deadline_ticks: TIMER_DEADLINE,
        kind,
        ordering_key: sequence,
        coalescing: TimerCoalescingPolicy::CoalesceLatest,
        lateness: TimerLatenessPolicy::DeliverRegardless,
        overload,
        resource_charge: TimerResourceCharge::single_slot(),
    }
}

pub(super) fn runnable_key(runnable_id: &str, occurrence_sequence: u64) -> RunnableKey {
    RunnableKey {
        service_id: FIXTURE_SERVICE_ID.to_string(),
        generation: FIXTURE_GENERATION,
        runnable_id: runnable_id.to_string(),
        occurrence_sequence,
    }
}

pub(super) struct EntropyStreamSpec<'a> {
    pub(super) stream_id: &'a str,
    pub(super) purpose: &'a str,
    pub(super) mode: EntropyMode,
    pub(super) explicit_simulation_seed: Option<u64>,
}

pub(super) struct BoundaryRefSpec<'a> {
    pub(super) live_ref: &'a str,
    pub(super) simulation_ref: &'a str,
    pub(super) trace_kind: &'a str,
}

pub(super) struct ProfileSeedSpec<'a> {
    pub(super) profile_id: &'a str,
    pub(super) profile_ref: &'a str,
    pub(super) kind: TimeProfileKind,
    pub(super) fairness_bound_turns: Option<u64>,
}

pub(super) fn entropy_stream_request(
    profile: &AdmittedTimeProfile,
    spec: EntropyStreamSpec<'_>,
) -> EntropyStreamRequest {
    EntropyStreamRequest {
        profile_ref: profile.profile_ref.clone(),
        stream_id: spec.stream_id.to_string(),
        purpose: spec.purpose.to_string(),
        capability_ref: HASH_C.to_string(),
        generation: FIXTURE_GENERATION,
        mode: spec.mode,
        explicit_simulation_seed: spec.explicit_simulation_seed,
        explicit_simulation_seed_ref: spec.explicit_simulation_seed.map(|_| HASH_B.to_string()),
    }
}

pub(super) fn virtual_value(profile: &AdmittedTimeProfile, ticks: u64) -> TimeValue {
    TimeValue::Virtual(VirtualInstant {
        profile_ref: profile.profile_ref.clone(),
        ticks,
    })
}

pub(super) fn select_boundary_ref(
    selection: Selection,
    spec: BoundaryRefSpec<'_>,
) -> molten_node_host::error::Result<String> {
    match selection {
        Selection::Live => Ok(spec.live_ref.to_string()),
        Selection::DeterministicSimulation => Ok(spec.simulation_ref.to_string()),
        Selection::Both => trace_ref(spec.trace_kind, &[spec.live_ref.to_string(), spec.simulation_ref.to_string()]),
    }
}

pub(super) fn trace_for_kinds(
    events: &[&Event],
    kinds: &[EventKind],
    trace_kind: &str,
) -> molten_node_host::error::Result<String> {
    let refs = events
        .iter()
        .filter(|event| kinds.contains(&event.kind))
        .map(|event| event.evidence_ref.clone())
        .collect::<Vec<_>>();
    trace_ref(trace_kind, &refs)
}

pub(super) fn count_events(events: &[&Event], kinds: &[EventKind]) -> molten_node_host::error::Result<u64> {
    u64::try_from(events.iter().filter(|event| kinds.contains(&event.kind)).count())
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("fabric-time event count overflow"))
}

pub(super) fn checked_increment(value: u64, label: &str) -> molten_node_host::error::Result<u64> {
    value
        .checked_add(1)
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("{label} overflow")))
}

pub(super) fn core_error(label: &str, error: impl std::fmt::Debug) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("{label}: {error:?}"))
}

pub(super) fn scheduler_owner(
    profile: &Profile,
) -> molten_node_host::error::Result<SchedulerRuntime<SimulationSchedulerWakeAdapter>> {
    let context =
        ExtensionClockContext::for_application(FIXTURE_SERVICE_ID.to_string(), FIXTURE_GENERATION, &profile.profile);
    Ok(SchedulerRuntime::activate(
        context,
        profile.profile.clone(),
        SimulationSchedulerWakeAdapter::activate(&profile.profile)?,
    )?)
}

pub(super) fn scheduler_command(
    owner: &mut SchedulerRuntime<SimulationSchedulerWakeAdapter>,
    command: SchedulerCommand,
) -> molten_node_host::error::Result<SchedulerTransition> {
    let key = match &command {
        SchedulerCommand::Wake { key, .. }
        | SchedulerCommand::Yield { key }
        | SchedulerCommand::Block { key }
        | SchedulerCommand::Complete { key }
        | SchedulerCommand::Cancel { key } => key.clone(),
    };
    let action = owner.command(command)?;
    let delivered = owner.effects_mut().drain_next();
    if matches!(action, SchedulerAction::Woken | SchedulerAction::Yielded) {
        let token = delivered.ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("simulation consumer received no admitted wake")
        })?;
        if owner.resolve_wake(token).is_none_or(|runnable| runnable.key != key)
            || owner.capacity_state().queue_usage == 0
        {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "simulation consumer observed an uncommitted scheduler wake",
            ));
        }
    } else if delivered.is_some() {
        return Err(molten_node_host::error::Failure::invalid_harness("simulation consumer received a denied wake"));
    }
    Ok(SchedulerTransition {
        next: owner.state().clone(),
        action,
        runnable: key,
    })
}

/// Fills the scheduler queue to its admitted depth and requires one more wake to be rejected as
/// overload.
pub(super) fn run_scheduler_saturation(
    profile: &Profile,
    events: &mut impl molten_preserves_core::bounded::VecSink<Event>,
    counters: &mut ScenarioCounters,
) -> molten_node_host::error::Result<()> {
    let saturation_fault = Fault::SaturateSchedulerQueue;
    let mut owner = scheduler_owner(profile)?;
    for index in 0..profile.profile.max_scheduler_queue_depth {
        let key = runnable_key(&format!("saturated-{index}"), owner.next_occurrence_sequence()?);
        let action = owner.command(SchedulerCommand::Wake {
            key: key.clone(),
            priority: 0,
        })?;
        let delivered = owner.effects_mut().drain_next().ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("saturation consumer received no admitted wake")
        })?;
        if action != SchedulerAction::Woken
            || owner.resolve_wake(delivered).is_none_or(|runnable| runnable.key != key)
            || owner.capacity_state().queue_usage != index.saturating_add(1)
        {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "saturation consumer observed inconsistent committed usage",
            ));
        }
    }
    let overflow = runnable_key("saturated-overflow", owner.next_occurrence_sequence()?);
    let overload = scheduler_command(&mut owner, SchedulerCommand::Wake {
        key: overflow,
        priority: 0,
    })?;
    validate_scheduler_fault_outcome(&saturation_fault, &overload)?;
    events.push_item(scheduler_transition(&profile.profile_ref, &overload)?);
    events.push_item(named_event(EventHeader {
        profile_ref: &profile.profile_ref,
        kind: EventKind::Fault,
        generation: FIXTURE_GENERATION,
        subject: "scheduler-queue",
        action: "saturated",
        ticks: profile.profile.max_scheduler_queue_depth,
    })?);
    counters.scheduler_events = checked_increment(counters.scheduler_events, "scheduler event count")?;
    counters.fault_events = checked_increment(counters.fault_events, "fault event count")?;
    Ok(())
}

pub(super) const RETENTION_TERMINAL_MODES: u64 = 3;
pub(super) const RETENTION_EVICTION_MARGIN: u64 = 1;
pub(super) const STALE_CALLBACK_OBSERVATION_MILLIS: u64 = 100;

pub(super) fn scheduler_snapshot<P: SchedulerWakePort>(
    owner: &SchedulerRuntime<P>,
    key: RunnableKey,
    action: SchedulerAction,
) -> SchedulerTransition {
    SchedulerTransition {
        next: owner.state().clone(),
        action,
        runnable: key,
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
    Ok(scheduler_snapshot(owner, key, action))
}
