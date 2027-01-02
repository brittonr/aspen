//! A new leader's recovery: once its election no-op commits and a quorum has reported, plan the
//! ordered recovery over the committed base log, propose it and its marker through Raft, and resume
//! the view (installing the recovered order everywhere) only after the marker commits.

/// Agree recovery when the coordinator is paused, its no-op is committed, and a quorum
/// reported.
pub(in super::super) fn progress_catchup(world: &mut super::super::model::cluster::FastPathWorld, node: usize) {
    let replica = &world.nodes[node];
    let Some(view) = replica
        .coordinator
        .as_ref()
        .filter(|coordinator| coordinator.gate.state().phase == molten_fastpath_core::succession::RecoveryPhase::Paused)
        .map(|coordinator| coordinator.view)
    else {
        return;
    };
    let is_noop_committed =
        replica.raft.log.iter().any(|entry| entry.term == view && entry.index <= replica.raft.commit_index);
    let reports: Vec<molten_fastpath_core::acceleration::recover::RecoveryReport> = if replica.reports_view == view {
        replica.reports.values().cloned().collect()
    } else {
        Vec::new()
    };
    if !is_noop_committed || reports.len() < world.quorums.majority {
        return;
    }
    let base_log: Vec<molten_fastpath_core::quorate::OperationIdentity> = world
        .catalog
        .command_projection(&replica.raft)
        .into_iter()
        .map(|index| world.workload[index].identity.clone())
        .collect();
    debug_assert!(is_noop_committed);
    debug_assert!(reports.len() >= world.quorums.majority);
    agree_catchup(world, node, view, &reports, &base_log);
}

fn agree_catchup(
    world: &mut super::super::model::cluster::FastPathWorld,
    node: usize,
    view: u64,
    reports: &[molten_fastpath_core::acceleration::recover::RecoveryReport],
    base_log: &[molten_fastpath_core::quorate::OperationIdentity],
) {
    let plan =
        match molten_fastpath_core::acceleration::recover::plan_recovery(reports, base_log, &world.recovery_quorums) {
            Ok(plan) => plan,
            Err(issue) => return world.count(&format!("recovery-refused:{issue}")),
        };
    let evidence = molten_fastpath_core::acceleration::recover::RecoveryEvidence {
        reports,
        base_log,
        quorums: &world.recovery_quorums,
    };
    let Some(coordinator) = world.nodes[node].coordinator.as_mut() else {
        return;
    };
    if let Err(issue) = coordinator.gate.agree(&plan, evidence) {
        return world.count(&format!("gate-refused:{issue}"));
    }
    coordinator.marker = Some(plan.marker);
    let ordered: Vec<usize> =
        plan.ordered.iter().filter_map(|operation| world.operation_index(&operation.command_ref)).collect();
    world.evidence.agreed.insert(view, ordered.clone());
    world.count("recovery-agreed");
    debug_assert!(reports.len() >= world.quorums.majority);
    debug_assert!(world.evidence.agreed.contains_key(&view));
    for operation in ordered {
        world.propose(node, super::super::model::cluster::OperationIndex(operation));
    }
    if world.has_defect(super::super::model::config::FastPathDefect::ResumeBeforeMarker) {
        if let Some(coordinator) = world.nodes[node].coordinator.as_mut() {
            coordinator.is_resumed_early = true;
        }
        let recovered = agreed_order(world, node);
        install_everywhere(world, node, view, &recovered);
    } else {
        world.propose_marker(node);
    }
}

/// The coordinator's agreed order (base log and recovered commands) by workload index.
fn agreed_order(world: &super::super::model::cluster::FastPathWorld, node: usize) -> Vec<usize> {
    world.nodes[node].coordinator.as_ref().map_or_else(Vec::new, |coordinator| {
        coordinator
            .gate
            .recovered()
            .iter()
            .filter_map(|operation| world.operation_index(&operation.command_ref))
            .collect()
    })
}

fn install_everywhere(
    world: &mut super::super::model::cluster::FastPathWorld,
    node: usize,
    view: u64,
    recovered: &[usize],
) {
    world.broadcast(node, &super::super::model::wire::Payload::Install {
        view,
        recovered: recovered.to_vec(),
    });
    world.install_view(node, super::super::model::cluster::LeaderIndex(node), view, recovered);
}

/// Apply one committed entry at `node`: the application ledger, the acceptance log's in-flight
/// window, and the leader's recovery gate and marker.
pub(in super::super) fn apply_committed(
    world: &mut super::super::model::cluster::FastPathWorld,
    node: usize,
    entry: &molten_raft_core::model::ReplicatedEntry,
) {
    match world.catalog.role(entry) {
        super::super::model::membership::EntryRole::Command(operation) => {
            apply_command(world, node, super::super::model::cluster::OperationIndex(operation))
        }
        super::super::model::membership::EntryRole::Marker { view } => commit_marker(world, node, view),
        super::super::model::membership::EntryRole::Other => {}
    }
}

fn apply_command(
    world: &mut super::super::model::cluster::FastPathWorld,
    node: usize,
    operation: super::super::model::cluster::OperationIndex,
) {
    let identity = world.workload[operation.0].identity.clone();
    let replica = &mut world.nodes[node];
    let applied = replica.application.converge(&identity);
    replica.log.observe_committed(&identity);
    if applied.is_ok_and(|outcome| outcome.is_applied) {
        replica.applied.push(operation.0);
    }
    let gate = replica.coordinator.as_mut().map(|coordinator| coordinator.gate.observe_base_commit(&identity));
    if let Some(Err(issue)) = gate {
        world.count(&format!("gate-refused:{issue}"));
    }
}

fn commit_marker(world: &mut super::super::model::cluster::FastPathWorld, node: usize, view: u64) {
    let Some(coordinator) = world.nodes[node].coordinator.as_mut().filter(|coordinator| coordinator.view == view)
    else {
        return;
    };
    let Some(marker) = coordinator.marker else {
        return;
    };
    let recovered = coordinator.gate.commit_marker(&marker).and_then(|()| {
        let recovered = coordinator.gate.recovered().to_vec();
        coordinator.gate.resume(view).map(|()| recovered)
    });
    let is_resumed_early = coordinator.is_resumed_early;
    debug_assert_eq!(coordinator.view, view);
    debug_assert_eq!(marker.base_view, view);
    match recovered {
        Err(issue) => world.count(&format!("gate-refused:{issue}")),
        Ok(_) if is_resumed_early => world.count("marker-after-early-resume"),
        Ok(recovered) => {
            world.count("recovery-marker-committed");
            let order: Vec<usize> =
                recovered.iter().filter_map(|operation| world.operation_index(&operation.command_ref)).collect();
            install_everywhere(world, node, view, &order);
        }
    }
}
