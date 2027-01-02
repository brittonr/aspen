//! The scoped leader's in-memory effect ports for `cluster`, and the recorded fast-path wire.

use crate::fabric_consistency::raft::ReplicaApplicationEffects;
use crate::fabric_consistency::raft::ReplicaControlEffects;
use crate::fabric_consistency::raft::ReplicaDurabilityEffects;
use crate::fabric_consistency::raft::ReplicaTimeEffects;
use crate::fabric_consistency::raft::ReplicaTransportEffects;

type Envelope = crate::fabric_consistency::raft::ReplicaMessageEnvelope;
type Entry = crate::fabric_consistency::raft::ReplicatedEntry;

fn effect_ref(label: &str) -> crate::failures::Result<String> {
    Ok(super::super::test_ref(label))
}

pub(super) fn identity(
    plan: &crate::fabric_consistency::raft::ReplicaStartPlan,
) -> crate::fabric_consistency::raft::ReplicaRuntimePortIdentity {
    crate::fabric_consistency::raft::ReplicaRuntimePortIdentity {
        service_id: plan.service_id.clone(),
        service_generation: plan.state.profile.service_generation,
        group_binding_ref: plan.state.profile.group_binding_ref.clone(),
        application_manifest_ref: plan.application_manifest_ref.clone(),
        protocol_ref: plan.state.profile.protocol_ref.clone(),
        durable_log_ref: plan.state.profile.durable_log_ref.clone(),
        snapshot_store_ref: plan.state.profile.snapshot_store_ref.clone(),
        timer_profile_ref: plan.state.profile.timer_profile_ref.clone(),
        entropy_profile_ref: plan.state.profile.entropy_profile_ref.clone(),
        membership_ref: plan.state.membership.membership_ref.clone(),
        placement_ref: plan.state.profile.placement_ref.clone(),
        fencing_ref: plan.state.profile.fencing_ref.clone(),
        supervision_ref: plan.state.profile.supervision_ref.clone(),
        resource_profile_ref: plan.state.profile.resource_profile_ref.clone(),
        fabric_binding_refs: plan.port_binding_refs.clone(),
    }
}

/// The durability, time, application, and control ports: every effect succeeds with a fixed ref.
pub(in super::super) struct Quiet;

impl ReplicaDurabilityEffects for Quiet {
    fn persist_rebuild_marker(
        &mut self,
        _rebuild: Option<crate::fabric_consistency::raft::RebuildCause>,
    ) -> crate::failures::Result<String> {
        effect_ref("cluster-rebuild-marker")
    }

    fn persist_hard_state(
        &mut self,
        _term: u64,
        _voted: Option<&str>,
        _recovery: crate::fabric_consistency::raft::HardStateRecovery,
    ) -> crate::failures::Result<String> {
        effect_ref("cluster-hard-state")
    }

    fn persist_entries(&mut self, _truncate: Option<u64>, _entries: &[Entry]) -> crate::failures::Result<String> {
        effect_ref("cluster-entries")
    }

    fn flush_log(&mut self, _through_index: u64) -> crate::failures::Result<String> {
        effect_ref("cluster-flush")
    }

    fn persist_commit(&mut self, _through_index: u64) -> crate::failures::Result<String> {
        effect_ref("cluster-commit")
    }

    fn persist_snapshot(
        &mut self,
        _snapshot: &crate::fabric_consistency::raft::ReplicaSnapshot,
        _suffix_retention: crate::fabric_consistency::raft::SuffixRetention,
        _retained: &crate::fabric_consistency::raft::ReplicaRetainedState<'_>,
    ) -> crate::failures::Result<String> {
        effect_ref("cluster-snapshot")
    }
}

impl ReplicaTimeEffects for Quiet {
    fn arm_election_timer(
        &mut self,
        _timer_ref: &str,
        _arm: crate::fabric_consistency::raft::ElectionArm,
    ) -> crate::failures::Result<String> {
        effect_ref("cluster-election-timer")
    }

    fn arm_heartbeat_timer(&mut self) -> crate::failures::Result<String> {
        effect_ref("cluster-heartbeat-timer")
    }
}

impl ReplicaApplicationEffects for Quiet {
    fn restore_snapshot(
        &mut self,
        _snapshot: &crate::fabric_consistency::raft::ReplicaSnapshot,
    ) -> crate::failures::Result<String> {
        effect_ref("cluster-restore")
    }

    fn apply_committed(&mut self, _entries: &[Entry]) -> crate::failures::Result<String> {
        effect_ref("cluster-apply")
    }
}

impl ReplicaControlEffects for Quiet {
    fn proposal_outcome(
        &mut self,
        _request_ref: &str,
        _disposition: crate::fabric_consistency::raft::ProposalDisposition,
        _committed_index: Option<u64>,
    ) -> crate::failures::Result<String> {
        effect_ref("cluster-proposal-outcome")
    }

    fn read_outcome(
        &mut self,
        _request_ref: &str,
        _mode: crate::fabric_consistency::ReadMode,
        _disposition: crate::fabric_consistency::raft::ReadDisposition,
        _observed_index: u64,
    ) -> crate::failures::Result<String> {
        effect_ref("cluster-read-outcome")
    }

    fn lifecycle_changed(
        &mut self,
        _lifecycle: crate::fabric_consistency::raft::ReplicaLifecycle,
    ) -> crate::failures::Result<String> {
        effect_ref("cluster-lifecycle")
    }
}

/// The Raft transport: every envelope is accepted and held until the test routes it.
#[derive(Default)]
pub(in super::super) struct Outbox {
    pub(super) held: Vec<Envelope>,
}

impl ReplicaTransportEffects for Outbox {
    fn send_round<'a>(
        &'a mut self,
        envelopes: &'a [&'a Envelope],
    ) -> crate::fabric_consistency::raft::ReplicaSendRoundFuture<'a> {
        self.held.extend(envelopes.iter().map(|envelope| (*envelope).clone()));
        let results: Vec<crate::failures::Result<String>> =
            envelopes.iter().map(|_| effect_ref("cluster-send")).collect();
        Box::pin(async move { results })
    }
}

/// The fast-path wire of a service under test. Its counters and its failure switch are shared, so
/// they still read back after an inactive service dropped the transport it was handed, and a
/// restarted service's wire fails or recovers with them.
#[derive(Debug, Clone, Default)]
pub(in super::super) struct Recording {
    sent: std::rc::Rc<std::cell::Cell<usize>>,
    polled: std::rc::Rc<std::cell::Cell<usize>>,
    is_failing: std::rc::Rc<std::cell::Cell<bool>>,
}

impl Recording {
    pub(in super::super) fn sent(&self) -> usize {
        self.sent.get()
    }

    pub(in super::super) fn polled(&self) -> usize {
        self.polled.get()
    }

    /// Make every later receive fail, as a dead fast-path ingress would, or recover.
    pub(in super::super) fn set_failing(&self, is_failing: bool) {
        self.is_failing.set(is_failing);
    }
}

impl crate::fabric_consistency::fastpath::shell::FastPathTransport for Recording {
    fn send_frame<'a>(
        &'a mut self,
        _frame: &'a crate::fabric_consistency::fastpath::shell::FastPathFrame,
    ) -> crate::fabric_consistency::fastpath::shell::FastPathSendFuture<'a> {
        self.sent.set(self.sent.get().saturating_add(1));
        Box::pin(async { Ok(()) })
    }

    fn receive_frame(
        &mut self,
    ) -> crate::failures::Result<Option<crate::fabric_consistency::fastpath::shell::FastPathFrame>> {
        self.polled.set(self.polled.get().saturating_add(1));
        if self.is_failing.get() {
            return Err(crate::failures::Failure::invalid_harness("injected fast-path ingress failure"));
        }
        Ok(None)
    }
}
