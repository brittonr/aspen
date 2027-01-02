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
    Ok((live_initial, simulation_initial, events))
}
