//! Fast-attempt launch and proposer promise/availability queries for the leader side.

type Collector = molten_fastpath_core::acceleration::muster::AttemptCollector;
type PathKind = molten_fastpath_core::acceleration::tether::PathKind;

pub(super) fn promise<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &super::super::FastPathReplica<D, B, R>,
) -> molten_fastpath_core::quorate::ProposerPromise {
    let is_order_broken = node.lead.as_ref().is_none_or(super::lead::Leadership::is_order_broken);
    molten_fastpath_core::quorate::ProposerPromise {
        proposer_id: node.config.node_id.clone(),
        acceleration_view: node.log.scope().acceleration_view,
        base_view: node.term,
        proposal_order_preserved: node.buffer.preserves_order() && !is_order_broken,
    }
}

/// Base and fast availability over the replicas heard from in this term.
pub(in super::super) fn availability<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &super::super::FastPathReplica<D, B, R>,
) -> molten_fastpath_core::acceleration::compose::PathAvailability {
    let live = node.config.voters.intersection(&node.reachable).count();
    molten_fastpath_core::acceleration::compose::PathAvailability {
        base_available: live >= node.config.quorums.majority,
        fast_available: live >= node.config.quorums.superquorum,
    }
}

/// Start the fast attempt of a released command when it was acknowledged locally, routing
/// chose the fast path, no fault stopped fast attempts, and the in-flight bound has room.
pub(super) fn start_attempt<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &mut super::super::FastPathReplica<D, B, R>,
    queued: super::lead::QueuedProposal,
) {
    let Some(acknowledgement) = queued.acknowledgement else {
        let reason = molten_fastpath_core::quorate::FallbackReason::Conflict;
        return node.count_fallback(super::super::FallbackClass::Attempt(reason));
    };
    let avail = availability(node);
    let route = node.fault.is_none().then(|| node.router.route(avail));
    node.last_route = route.or(node.last_route);
    let Some(route) = route.filter(molten_fastpath_core::acceleration::helm::RouteDecision::attempts_fast_path) else {
        return node.count_fallback(super::super::FallbackClass::RoutedOriginalOnly);
    };
    let purpose = super::super::attempt_purpose(&route);
    let inflight = node.lead.as_ref().map_or(0, |lead| lead.attempts.len());
    let is_within_bound =
        usize::try_from(node.config.resources.max_inflight_fast_attempts).is_ok_and(|bound| inflight < bound);
    if !is_within_bound {
        return node.count_fallback(super::super::FallbackClass::ResourceExhausted);
    }
    let scope = molten_fastpath_core::acceleration::muster::AttemptScope {
        fast: super::lead::submission(node, PathKind::Fast, &queued.operation),
        original: super::lead::submission(node, PathKind::Original, &queued.operation),
        replicas: node.config.voters.clone(),
        active_proposers: std::iter::once(node.config.node_id.clone()).collect(),
        promises: vec![promise(node)],
        is_original_path_available: avail.base_available,
        fanout_bound: node.config.resources.max_fanout_per_attempt,
    };
    let Ok(mut collector) = Collector::new(scope) else {
        return node.count_fallback(super::super::FallbackClass::ResourceExhausted);
    };
    let acknowledged = usize::from(collector.observe_ack(*acknowledgement).is_ok());
    if let Ok(peak) = u32::try_from(inflight.saturating_add(1)) {
        node.peak_inflight = node.peak_inflight.max(peak);
    }
    if let Some(lead) = node.lead.as_mut() {
        lead.attempts.insert(queued.request_ref.clone(), super::lead::Attempt {
            collector,
            acknowledged,
            purpose,
        });
    }
    debug_assert!(acknowledged <= 1);
    debug_assert!(!queued.request_ref.is_empty());
    super::settle::decide_attempt(node, &queued.request_ref);
}
