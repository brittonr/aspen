//! Fast-attempt launch and proposer promise/availability queries for the leader side.

type Collector = molten_fastpath_core::acceleration::muster::AttemptCollector;
type PathKind = molten_fastpath_core::acceleration::tether::PathKind;

impl<D: super::super::AcceptanceDurability, B: super::super::ProposalBuffer, R: super::super::FastPathRouter>
    super::super::FastPathNode<D, B, R>
{
    pub(super) fn promise(&self) -> molten_fastpath_core::quorate::ProposerPromise {
        let is_order_broken = self.lead.as_ref().is_none_or(super::lead::Leadership::is_order_broken);
        molten_fastpath_core::quorate::ProposerPromise {
            proposer_id: self.config.node_id.clone(),
            acceleration_view: self.log.scope().acceleration_view,
            base_view: self.term,
            proposal_order_preserved: self.buffer.preserves_order() && !is_order_broken,
        }
    }

    /// Base and fast availability over the replicas heard from in this term.
    pub fn availability(&self) -> molten_fastpath_core::acceleration::compose::PathAvailability {
        let live = self.config.voters.intersection(&self.reachable).count();
        molten_fastpath_core::acceleration::compose::PathAvailability {
            base_available: live >= self.config.quorums.majority,
            fast_available: live >= self.config.quorums.superquorum,
        }
    }

    /// Start the fast attempt of a released command when it was acknowledged locally, routing
    /// chose the fast path, no fault stopped fast attempts, and the in-flight bound has room.
    pub(super) fn start_attempt(&mut self, queued: super::lead::QueuedProposal) {
        let Some(acknowledgement) = queued.acknowledgement else {
            let reason = molten_fastpath_core::quorate::FallbackReason::Conflict;
            return self.count_fallback(super::super::FallbackClass::Attempt(reason));
        };
        let availability = self.availability();
        let route = self.fault.is_none().then(|| self.router.route(availability));
        self.last_route = route.or(self.last_route);
        let Some(route) = route.filter(molten_fastpath_core::acceleration::helm::RouteDecision::attempts_fast_path)
        else {
            return self.count_fallback(super::super::FallbackClass::RoutedOriginalOnly);
        };
        let purpose = super::super::attempt_purpose(&route);
        let inflight = self.lead.as_ref().map_or(0, |lead| lead.attempts.len());
        let is_within_bound =
            usize::try_from(self.config.resources.max_inflight_fast_attempts).is_ok_and(|bound| inflight < bound);
        if !is_within_bound {
            return self.count_fallback(super::super::FallbackClass::ResourceExhausted);
        }
        let scope = molten_fastpath_core::acceleration::muster::AttemptScope {
            fast: self.submission(PathKind::Fast, &queued.operation),
            original: self.submission(PathKind::Original, &queued.operation),
            replicas: self.config.voters.clone(),
            active_proposers: std::iter::once(self.config.node_id.clone()).collect(),
            promises: vec![self.promise()],
            is_original_path_available: availability.base_available,
            fanout_bound: self.config.resources.max_fanout_per_attempt,
        };
        let Ok(mut collector) = Collector::new(scope) else {
            return self.count_fallback(super::super::FallbackClass::ResourceExhausted);
        };
        let acknowledged = usize::from(collector.observe_ack(*acknowledgement).is_ok());
        if let Ok(peak) = u32::try_from(inflight.saturating_add(1)) {
            self.peak_inflight = self.peak_inflight.max(peak);
        }
        if let Some(lead) = self.lead.as_mut() {
            lead.attempts.insert(queued.request_ref.clone(), super::lead::Attempt {
                collector,
                acknowledged,
                purpose,
            });
        }
        self.decide_attempt(&queued.request_ref);
    }
}
