//! The fast-path status readback the operator surface consumes, and the evidence scope and replica
//! binding the service records its admission against. The readback reports base and fast health
//! separately, never admits production, and carries the descriptor's non-claims.

type Descriptor = molten_fastpath_core::acceleration::blueprint::ProfileDescriptor;
type State = crate::fabric_consistency::raft::ReplicaState;
type Decision = molten_fastpath_core::acceleration::compose::SelectionDecision;

/// One readback of a fast-path service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastPathReadback {
    pub node_id: String,
    pub is_active: bool,
    pub inactive_reason: Option<super::super::InactiveReason>,
    pub admission: molten_fastpath_core::acceleration::ledger::AdmissionOutcome,
    pub issues: Vec<molten_fastpath_core::acceleration::compose::CompatibilityIssue>,
    pub selection: molten_fastpath_core::envelope::SelectionMode,
    pub base_term: u64,
    pub acceleration_view: u64,
    pub is_leading: bool,
    pub recovery_phase: Option<molten_fastpath_core::succession::RecoveryPhase>,
    /// Base and fast availability over the replicas heard from this term, reported separately.
    pub availability: Option<molten_fastpath_core::acceleration::compose::PathAvailability>,
    /// The three-replica limit: the fast path needs every replica.
    pub is_every_replica_required: bool,
    pub resources: molten_fastpath_core::acceleration::blueprint::ResourceEnvelope,
    pub inflight_attempts: usize,
    pub peak_inflight_attempts: u32,
    pub counters: super::super::FastPathCounters,
    pub send_failures: u64,
    pub fault: Option<super::super::FastPathFault>,
    pub is_order_promise_broken: bool,
    /// The routing decision of the latest routed attempt; `None` while inactive or before one.
    pub route: Option<molten_fastpath_core::acceleration::helm::RouteDecision>,
    pub evidence_ref: String,
    pub evidence_records: usize,
    /// Always false: no fast-path decision admits production.
    pub is_production_admitted: bool,
    pub non_claims: std::collections::BTreeSet<String>,
}

fn admission_outcome(decision: &Decision) -> molten_fastpath_core::acceleration::ledger::AdmissionOutcome {
    match decision {
        Decision::BaseOnly => molten_fastpath_core::acceleration::ledger::AdmissionOutcome::BaseOnly,
        Decision::Admitted(_) => molten_fastpath_core::acceleration::ledger::AdmissionOutcome::Admitted,
        Decision::FallbackToBase(_) => molten_fastpath_core::acceleration::ledger::AdmissionOutcome::FallbackToBase,
        Decision::Denied(_) => molten_fastpath_core::acceleration::ledger::AdmissionOutcome::Denied,
    }
}

impl<T: super::super::FastPathTransport, R: super::super::FastPathRouter, B: super::super::ProposalBuffer>
    super::super::FastPathRuntime<T, R, B>
{
    /// The current readback.
    // r[impl molten.consensus.fast_path_acceleration.nonclaims]
    pub fn status(&self) -> crate::failures::Result<FastPathReadback> {
        let node = self.active.as_ref().map(|active| &active.node);
        let quorums = match &self.decision {
            Decision::Admitted(composite) => Some(composite.quorums),
            Decision::BaseOnly | Decision::FallbackToBase(_) | Decision::Denied(_) => None,
        };
        debug_assert!(!self.node_id.is_empty());
        debug_assert!(!self.descriptor.non_claims.is_empty());
        Ok(FastPathReadback {
            node_id: self.node_id.clone(),
            is_active: node.is_some(),
            inactive_reason: self.inactive,
            admission: admission_outcome(&self.decision),
            issues: self.decision.issues().to_vec(),
            selection: self.descriptor.environment.selection,
            base_term: node.map_or(self.base_term, super::super::FastPathReplica::term),
            acceleration_view: node.map_or(0, super::super::FastPathReplica::acceleration_view),
            is_leading: node.is_some_and(super::super::FastPathReplica::is_leading),
            recovery_phase: node.map(|node| node.gate().state().phase.clone()),
            availability: node.map(super::super::FastPathReplica::availability),
            is_every_replica_required: quorums.is_some_and(|quorums| quorums.fast_path_requires_every_replica),
            resources: self.descriptor.resources,
            inflight_attempts: node.map_or(0, super::super::FastPathReplica::inflight_attempts),
            peak_inflight_attempts: node.map_or(0, super::super::FastPathReplica::peak_inflight),
            counters: node.map(super::super::FastPathReplica::counters).unwrap_or_default(),
            send_failures: self.active.as_ref().map_or(0, |active| active.send_failures),
            fault: node.and_then(super::super::FastPathReplica::fault).cloned(),
            is_order_promise_broken: node.is_some_and(super::super::FastPathReplica::is_order_broken),
            route: node.and_then(super::super::FastPathReplica::last_route),
            evidence_ref: self.ledger.ledger_ref()?,
            evidence_records: self.ledger.entries().len(),
            is_production_admitted: false,
            non_claims: self.descriptor.non_claims.clone(),
        })
    }

    /// Record one aggregate health window, from the previous window's end to now on the time port:
    /// the window's attempts, fast commits, fallbacks, and conflicts, its measured fast and base
    /// latency samples, availability, and resource peaks. The latency samples are whatever this
    /// environment measured; they support no performance claim.
    // r[impl molten.consensus.fast_path_acceleration.evidence]
    pub fn record_aggregate(&mut self, window_ref: &str) -> crate::failures::Result<Option<String>> {
        let Some(node) = self.active.as_ref().map(|active| &active.node) else {
            return Ok(None);
        };
        let measured = self.telemetry.take_window()?;
        let counters = node.counters();
        let since = std::mem::replace(&mut self.aggregated, counters);
        let fast_commits = counters.fast_commits.saturating_sub(since.fast_commits);
        let fallbacks = counters.fallbacks.saturating_sub(since.fallbacks);
        let window = molten_fastpath_core::acceleration::ledger::AggregateWindow {
            window_ref: window_ref.to_owned(),
            first_tick: measured.first_tick,
            last_tick: measured.last_tick,
            attempts: fast_commits.saturating_add(fallbacks),
            fast_commits,
            fallbacks,
            conflicts: counters.conflicts.saturating_sub(since.conflicts),
            fast_latency: measured.fast_latency,
            base_latency: measured.base_latency,
            availability: node.availability(),
            peaks: molten_fastpath_core::acceleration::ledger::ResourcePeaks {
                inflight_fast_attempts: node.peak_inflight(),
                recovery_set: 0,
                fanout: u32::try_from(node.config().voters.len().saturating_sub(1))
                    .map_err(|_| crate::failures::Failure::invalid_harness("fast-path fan-out exceeds its bound"))?,
            },
        };
        debug_assert!(window.last_tick >= window.first_tick);
        debug_assert!(window.attempts >= window.fast_commits);
        self.ledger
            .append(molten_fastpath_core::acceleration::ledger::EvidencePayload::AggregateHealth(window))
    }
}

/// The evidence scope of a service: group, service profile, both engines, environment, epochs.
pub(in super::super) fn evidence_scope(
    descriptor: &Descriptor,
    service_profile_ref: &str,
    state: &State,
) -> molten_fastpath_core::acceleration::ledger::EvidenceScope {
    molten_fastpath_core::acceleration::ledger::EvidenceScope {
        group_ref: state.profile.group_binding_ref.clone(),
        service_profile_ref: service_profile_ref.to_owned(),
        acceleration: descriptor.identity.clone(),
        generation: descriptor.generation,
        base: descriptor.base.clone(),
        environment_ref: descriptor.environment.environment_ref.clone(),
        config_epoch: state.membership.config_epoch,
        fencing_epoch: state.profile.fencing_epoch,
    }
}

/// The running replica's binding, read from its state: what a service profile must declare.
pub fn replica_binding(
    descriptor: &Descriptor,
    state: &State,
) -> molten_fastpath_core::acceleration::compose::berth::ReplicaBinding {
    molten_fastpath_core::acceleration::compose::berth::ReplicaBinding {
        implementation_profile: descriptor.base.implementation_profile.clone(),
        replica_profile_ref: state.profile.profile_ref.clone(),
        group_binding_ref: state.profile.group_binding_ref.clone(),
        placement_ref: state.profile.placement_ref.clone(),
        fencing_ref: state.profile.fencing_ref.clone(),
        membership: molten_fastpath_core::acceleration::blueprint::MembershipMode::Static,
        membership_ref: state.membership.membership_ref.clone(),
        config_epoch: state.membership.config_epoch,
        voters: state.membership.voters.iter().cloned().collect(),
    }
}
