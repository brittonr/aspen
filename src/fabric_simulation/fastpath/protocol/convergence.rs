//! Path convergence: each committed path result reaches the extension once, through the
//! coordinator's session-keyed reply ledger, and both paths carry one canonical operation.

/// The original path committed the leader's proposal `request_ref`.
pub(in super::super) fn original_committed(
    world: &mut super::super::model::cluster::FastPathWorld,
    node: usize,
    request_ref: &str,
) {
    let Some(operation) = world.request_index(request_ref) else {
        return;
    };
    let Some(view) = world.nodes[node].coordinator.as_ref().map(|coordinator| coordinator.view) else {
        return;
    };
    let scope = attempt_scope(world, node, super::super::model::cluster::OperationIndex(operation), view);
    let bound = scope.original.operation.clone();
    let result = molten_fastpath_core::acceleration::tether::PathResult {
        submission: scope.original,
        outcome: molten_fastpath_core::acceleration::tether::NormalizedOutcome::Committed,
    };
    reply_for_committed(world, node, &bound, &result);
}

pub(in super::super) fn reply_for_committed(
    world: &mut super::super::model::cluster::FastPathWorld,
    node: usize,
    bound: &molten_fastpath_core::acceleration::tether::CanonicalOperation,
    result: &molten_fastpath_core::acceleration::tether::PathResult,
) {
    let Some(coordinator) = world.nodes[node].coordinator.as_mut() else {
        return;
    };
    let is_replied = coordinator.replies.applied_session_operation(&bound.identity).is_some();
    match molten_fastpath_core::acceleration::tether::converge_path_result(&mut coordinator.replies, bound, result) {
        Ok(Some(_)) if is_replied => {
            world.evidence.duplicate_replies = world.evidence.duplicate_replies.saturating_add(1)
        }
        Ok(Some(_)) => world.count("reply-delivered"),
        Ok(None) => world.count("reply-suppressed"),
        Err(issue) => world.count(&format!("reply-refused:{issue}")),
    }
}

pub(in super::super) fn attempt_scope(
    world: &super::super::model::cluster::FastPathWorld,
    node: usize,
    operation: super::super::model::cluster::OperationIndex,
    view: u64,
) -> molten_fastpath_core::acceleration::muster::AttemptScope {
    let proposer = world.nodes[node].id.clone();
    let submission = |path| molten_fastpath_core::acceleration::tether::PathSubmission {
        path,
        operation: molten_fastpath_core::acceleration::tether::CanonicalOperation {
            identity: world.workload[operation.0].identity.clone(),
            fencing_epoch: super::super::model::membership::GROUP_EPOCH,
        },
        proposer_id: proposer.clone(),
        acceleration_view: view,
        base_view: view,
    };
    let is_guarded = !world.has_defect(super::super::model::config::FastPathDefect::MissingProposerAcknowledgement);
    debug_assert!(!proposer.is_empty());
    debug_assert!(world.input.voters.voters() > 0);
    molten_fastpath_core::acceleration::muster::AttemptScope {
        fast: submission(molten_fastpath_core::acceleration::tether::PathKind::Fast),
        original: submission(molten_fastpath_core::acceleration::tether::PathKind::Original),
        replicas: world.recovery_quorums.replicas.clone(),
        active_proposers: is_guarded.then(|| proposer.clone()).into_iter().collect::<std::collections::BTreeSet<_>>(),
        promises: is_guarded
            .then(|| molten_fastpath_core::quorate::ProposerPromise {
                proposer_id: proposer.clone(),
                acceleration_view: view,
                base_view: view,
                proposal_order_preserved: true,
            })
            .into_iter()
            .collect(),
        is_original_path_available: true,
        fanout_bound: world.input.voters.voters(),
    }
}
