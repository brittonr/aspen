use super::*;

pub(super) const HASH_A: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(super) const HASH_B: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
pub(super) const HASH_C: &str = "blake3:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
pub(super) const FIXTURE_SERVICE_ID: &str = "molten.fixture.fabric-time.service";
pub(super) const FIXTURE_GENERATION: u64 = 1;
pub(super) const PROFILE_MAX_TICKS: u64 = 1_000_000_000;
pub(super) const PROFILE_MAX_TIMERS: u64 = 64;
pub(super) const PROFILE_MAX_RUNNABLES: u64 = 64;
pub(super) const PROFILE_MAX_ENTROPY_REQUEST: u64 = 1_024;
pub(super) const PROFILE_MAX_ENTROPY_TOTAL: u64 = 65_536;
pub(super) const PROFILE_MAX_CONCURRENCY: u64 = 8;
pub(super) const PROFILE_MAX_QUEUE: u64 = 16;
pub(super) const PROFILE_FAIRNESS_TURNS: u64 = 4;
pub(super) const WALL_BASE_NANOS: u64 = 1_700_000_000_000_000_000;
pub(super) const TIMER_DEADLINE: u64 = 10;
pub(super) const TIMER_PERIOD: u64 = 10;
pub(super) const TIMER_OBSERVATION: u64 = 35;
pub(super) const TIMER_DELAY_FAULT: u64 = 5;
pub(super) const PERIODIC_TIMER_SEQUENCE: u64 = 10;
pub(super) const DELAYED_TIMER_SEQUENCE: u64 = 11;
pub(super) const DROPPED_TIMER_SEQUENCE: u64 = 12;
pub(super) const CANCELLED_TIMER_SEQUENCE: u64 = 13;
pub(super) const ACTIVE_TIMER_SLOTS_AFTER_PERIODIC: u64 = 1;
pub(super) const ACTIVE_TIMER_SLOTS_AFTER_DELAYED: u64 = 2;
pub(super) const ACTIVE_TIMER_SLOTS_BEFORE_CANCELLATION: u64 = 3;
pub(super) const WALL_JUMP_FAULT: u64 = 25;
pub(super) const ENTROPY_SEED: u64 = 0xA5A5_5A5A_A5A5_5A5A;
pub(super) const ENTROPY_BYTE_COUNT: u64 = 16;
pub(super) const ENTROPY_CHOICE_BOUND: u64 = 11;
pub(super) const DEADLINE_TARGET: u64 = 50;
pub(super) const DEADLINE_OBSERVATION: u64 = 40;
pub(super) const LEASE_EXPIRY: u64 = 60;
pub(super) const FENCING_TOKEN: u64 = 2;
pub(super) const PREVIOUS_FENCING_TOKEN: u64 = 1;
pub(super) const RETRY_ATTEMPTS: u64 = 3;
pub(super) const RETRY_BASE: u64 = 5;
pub(super) const RETRY_MAXIMUM: u64 = 20;
pub(super) const RETRY_JITTER: u64 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum Selection {
    Live,
    DeterministicSimulation,
    Both,
}

impl Selection {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::DeterministicSimulation => "deterministic-simulation",
            Self::Both => "both",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutableRun {
    pub selection: Selection,
    pub live_profile: Profile,
    pub simulation_profile: Profile,
    pub port_descriptor_refs: Vec<String>,
    pub live_conformance: AdapterConformanceObservation,
    pub simulation_conformance: AdapterConformanceObservation,
    pub events: Vec<Event>,
    pub report: Run,
    pub production_entropy_source: String,
}

// r[impl molten.fabric_time.live_sim_parity]
// r[impl molten.fabric_time.final_validation]
pub fn run_executable(selection: Selection) -> molten_node_host::error::Result<ExecutableRun> {
    let [live_profile, simulation_profile] = admitted_profiles()?;
    let port_descriptor_refs = validate_ports(&live_profile, &simulation_profile)?;

    let mut live_clock = LiveClockAdapter::new(&live_profile.profile, PROFILE_MAX_TICKS)?;
    let first_live_wall = live_clock.observe_wall()?;
    let live_conformance =
        run_timer_adapter_conformance(&live_profile.profile, &mut live_clock, FIXTURE_SERVICE_ID, FIXTURE_GENERATION)?;
    let second_live_wall = live_clock.observe_wall()?;
    let live_wall_decision = classify_live_wall(&first_live_wall, &second_live_wall)?;

    let mut virtual_clock = VirtualClockAdapter::new(&simulation_profile.profile, SimulationOrigin {
        initial_virtual_ticks: 0,
        wall_base_nanos: WALL_BASE_NANOS,
    })?;
    let simulation_conformance = run_timer_adapter_conformance(
        &simulation_profile.profile,
        &mut virtual_clock,
        FIXTURE_SERVICE_ID,
        FIXTURE_GENERATION,
    )?;
    ensure_shared_conformance(&live_conformance, &simulation_conformance)?;

    let (live_ref, simulation_ref) = (&live_profile.profile_ref, &simulation_profile.profile_ref);
    let live_final_ticks = live_clock.now_ticks()?;
    let simulation_initial_ticks = virtual_clock.now_ticks()?;
    let (live_initial, simulation_initial, mut events) =
        build_initial_events(&live_profile, &simulation_profile, &live_wall_decision, InitialTicks {
            live_ticks: live_final_ticks,
            sim_ticks: simulation_initial_ticks,
        })?;

    let _counters = run_simulation_scenarios(&simulation_profile, &mut virtual_clock, &mut events)?;
    let production_entropy_source = run_production_entropy_scenario(&live_profile, &mut events)?;
    let live_terminal = conformance_event(ConformanceEventSpec {
        profile_ref: live_ref,
        subject: "live-run-state",
        action: "completed",
        ticks: live_final_ticks,
    })?;
    let simulation_terminal = conformance_event(ConformanceEventSpec {
        profile_ref: simulation_ref,
        subject: "simulation-run-state",
        action: "completed",
        ticks: virtual_clock.now_ticks()?,
    })?;
    events.push(live_terminal.clone());
    events.push(simulation_terminal.clone());

    let final_time_ticks = match selection {
        Selection::Live => live_final_ticks,
        Selection::DeterministicSimulation | Selection::Both => virtual_clock.now_ticks()?,
    };
    let boundaries = [&live_initial, &simulation_initial, &live_terminal, &simulation_terminal];
    let profile_refs = [
        live_profile.profile_ref.as_str(),
        simulation_profile.profile_ref.as_str(),
    ];
    let report = run_report(selection, &events, profile_refs, final_time_ticks, boundaries)?;
    debug_assert!(!events.is_empty());
    debug_assert!(!port_descriptor_refs.is_empty());
    Ok(ExecutableRun {
        selection,
        live_profile,
        simulation_profile,
        port_descriptor_refs,
        live_conformance,
        simulation_conformance,
        events,
        report,
        production_entropy_source,
    })
}

pub(super) struct ConformanceEventSpec<'a> {
    pub(super) profile_ref: &'a str,
    pub(super) subject: &'a str,
    pub(super) action: &'a str,
    pub(super) ticks: u64,
}

pub(super) fn conformance_event(spec: ConformanceEventSpec<'_>) -> molten_node_host::error::Result<Event> {
    named_event(EventHeader {
        profile_ref: spec.profile_ref,
        kind: EventKind::Conformance,
        generation: FIXTURE_GENERATION,
        subject: spec.subject,
        action: spec.action,
        ticks: spec.ticks,
    })
}

/// The admitted live profile and the admitted deterministic simulation profile, in that order.
pub(super) fn admitted_profiles() -> molten_node_host::error::Result<[Profile; 2]> {
    let live_profile = admit_profile(&profile(ProfileSeedSpec {
        profile_id: "molten.fabric-time.live",
        profile_ref: HASH_A,
        kind: TimeProfileKind::Live,
        fairness_bound_turns: None,
    }))?;
    let simulation_profile = admit_profile(&profile(ProfileSeedSpec {
        profile_id: "molten.fabric-time.simulation",
        profile_ref: HASH_B,
        kind: TimeProfileKind::DeterministicSimulation,
        fairness_bound_turns: Some(PROFILE_FAIRNESS_TURNS),
    }))?;
    Ok([live_profile, simulation_profile])
}

pub(super) fn classify_live_wall(
    first: &WallClockObservation,
    second: &WallClockObservation,
) -> molten_node_host::error::Result<WallClockAnomalyDecision> {
    classify_wall_clock_observation(first, second, WallClockAnomalyPolicy {
        max_forward_jump_nanos: u64::MAX,
        max_uncertainty_nanos: PROFILE_MAX_TICKS,
    })
    .map_err(|error| core_error("classify live wall clock", error))
}

/// The run report over the events the selection covers, bounded by the selected initial and
/// terminal events. `boundaries` holds the live and simulation initial events, then the live and
/// simulation terminal events.
pub(super) fn run_report(
    selection: Selection,
    events: &[Event],
    [live_profile_ref, simulation_profile_ref]: [&str; 2],
    final_time_ticks: u64,
    [live_initial, simulation_initial, live_terminal, simulation_terminal]: [&Event; 4],
) -> molten_node_host::error::Result<Run> {
    let selected_events = events
        .iter()
        .filter(|event| match selection {
            Selection::Live => event.profile_ref == live_profile_ref,
            Selection::DeterministicSimulation => event.profile_ref == simulation_profile_ref,
            Selection::Both => true,
        })
        .collect::<Vec<_>>();
    let evidence_refs = selected_events.iter().map(|event| event.evidence_ref.clone()).collect::<Vec<_>>();
    let profile_ref = match selection {
        Selection::Live => live_profile_ref.to_string(),
        Selection::DeterministicSimulation | Selection::Both => simulation_profile_ref.to_string(),
    };
    let initial_state_ref = select_boundary_ref(selection, BoundaryRefSpec {
        live_ref: &live_initial.evidence_ref,
        simulation_ref: &simulation_initial.evidence_ref,
        trace_kind: "initial-state",
    })?;
    let terminal_outcome_ref = select_boundary_ref(selection, BoundaryRefSpec {
        live_ref: &live_terminal.evidence_ref,
        simulation_ref: &simulation_terminal.evidence_ref,
        trace_kind: "terminal-outcome",
    })?;
    let scheduler_trace_ref = trace_for_kinds(&selected_events, &[EventKind::Scheduler], "scheduler-choice-trace")?;
    let entropy_trace_ref = trace_for_kinds(&selected_events, &[EventKind::Entropy], "entropy-stream-trace")?;
    let fault_plan_ref = trace_for_kinds(&selected_events, &[EventKind::Fault, EventKind::ClockAnomaly], "fault-plan")?;
    debug_assert_eq!(evidence_refs.len(), selected_events.len());
    debug_assert!(!profile_ref.is_empty());
    run(RunReport {
        profile_ref,
        profile_kind: selection.as_str().to_string(),
        generation: FIXTURE_GENERATION,
        initial_state_ref,
        scheduler_trace_ref,
        entropy_trace_ref,
        fault_plan_ref,
        terminal_outcome_ref,
        final_time_ticks,
        timer_events: count_events(&selected_events, &[EventKind::Timer])?,
        scheduler_events: count_events(&selected_events, &[EventKind::Scheduler])?,
        entropy_events: count_events(&selected_events, &[EventKind::Entropy])?,
        deadline_lease_events: count_events(&selected_events, &[EventKind::Deadline, EventKind::Lease])?,
        fault_events: count_events(&selected_events, &[EventKind::Fault])?,
        live_clock_observed: selection != Selection::DeterministicSimulation,
        shared_conformance_passed: true,
        evidence_refs,
        non_claims: REQUIRED_TIME_NON_CLAIMS.to_vec(),
    })
}

pub(super) fn run_live_scheduler_scenario(profile: &Profile) -> molten_node_host::error::Result<Event> {
    let context =
        ExtensionClockContext::for_application(FIXTURE_SERVICE_ID.to_string(), FIXTURE_GENERATION, &profile.profile);
    let mut owner =
        SchedulerRuntime::activate(context, profile.profile.clone(), ThreadSchedulerWakeAdapter::default())?;
    let key = runnable_key("live-wakeup", owner.next_occurrence_sequence()?);
    let parked = std::thread::spawn(std::thread::park);
    let registration = owner.effects_mut().register(key.clone(), parked.thread().clone());
    let result = registration.map_err(SchedulerRuntimeError::Admission).and_then(|()| {
        owner.command(SchedulerCommand::Wake {
            key: key.clone(),
            priority: 0,
        })
    });
    if result.is_err() {
        parked.thread().unpark();
    }
    parked
        .join()
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("live scheduler wake target panicked"))?;
    result?;
    if !owner.effects_mut().unregister(&key) {
        return Err(molten_node_host::error::Failure::invalid_harness("live scheduler wake target cleanup failed"));
    }
    let choice = owner.choose(Some(&key))?;
    debug_assert_eq!(key.generation, FIXTURE_GENERATION);
    debug_assert!(choice.eligible_count > 0);
    scheduler_selection(&profile.profile_ref, &SchedulerSelection {
        next: owner.state().clone(),
        selected: key,
        choice_sequence: choice.choice_sequence,
        eligible_count: choice.eligible_count,
    })
}
