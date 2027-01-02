pub(super) fn plan(request_path: &std::path::Path, out: &std::path::Path) -> molten::failures::Result<()> {
    let request = super::read_request(request_path)?;
    let plan = molten_core::world_promotion::plan_rollout(&request).map_err(|issues| {
        molten::failures::Failure::invalid_harness(format!("world promotion planning denied: {issues:?}"))
    })?;
    let canonical = molten::world_promotion::canonical_rollout_plan(&plan)?;
    std::fs::write(out, &canonical.bytes)?;
    println!("plan_ref={}", plan.plan_ref);
    println!("candidate_head={}", plan.after.head);
    println!("reservation_count={}", plan.reservations.len());
    println!("external_effects_completed=false");
    println!("plan_out={}", out.display());
    Ok(())
}

pub(super) fn inspect_outbox(state_root: &std::path::Path) -> molten::failures::Result<()> {
    let store = super::open_store(state_root)?;
    let reservations = molten::world_promotion::WorldPromotionBookkeepingPort::list_reservations(&store)?;
    println!("reservation_count={}", reservations.len());
    for reservation in reservations {
        println!("reservation.{}={}", reservation.state.as_str(), reservation.reservation_ref);
    }
    println!("dispatch_authorized=false");
    Ok(())
}

pub(super) fn reconcile(state_root: &std::path::Path) -> molten::failures::Result<()> {
    let mut store = super::open_store(state_root)?;
    // This process holds the store, so an attempt still marked attempting was interrupted.
    let mut receipts = molten::world_promotion::LocalRolloutReceiptLog::open(state_root)?;
    let recovered = molten::world_promotion::recover_interrupted_attempts(&mut store, &mut receipts)?;
    let reservations = molten::world_promotion::WorldPromotionBookkeepingPort::list_reservations(&store)?;
    let unresolved = reservations
        .iter()
        .filter(|reservation| {
            matches!(
                reservation.state,
                molten_core::world_promotion::RolloutReleaseState::Uncertain
                    | molten_core::world_promotion::RolloutReleaseState::Conflict
                    | molten_core::world_promotion::RolloutReleaseState::Attempting
            )
        })
        .count();
    debug_assert!(unresolved <= reservations.len(), "unresolved reservations cannot exceed total reservations");
    debug_assert!(!state_root.as_os_str().is_empty(), "reconcile state_root path must be non-empty");
    println!("recovered_interrupted_attempts={}", recovered.len());
    for attempt in &recovered {
        println!("recovered_attempt={}", attempt.attempt_ref);
    }
    println!("reservation_count={}", reservations.len());
    println!("unresolved_count={unresolved}");
    println!("observation_first=true");
    println!("automatic_retry=false");
    Ok(())
}
