//! The bounded node loop: timer inbox and peer ingress until the input's run deadline, exporting
//! every committed apply and the observed leader, loss, read and recovery-horizon facts.

use super::*;
use crate::fabric_consistency::raft::live_cluster::Node;

pub(super) struct Driver<'a, W: std::io::Write> {
    node: Node,
    emitter: &'a mut Emitter<W>,
    exporter: Exporter,
    workload: Workload,
    reopen_term: Option<u64>,
    leader_term: Option<u64>,
    denied: u64,
}

impl<'a, W: std::io::Write> Driver<'a, W> {
    pub(super) fn new(
        node: Node,
        input: &GuestInput,
        launch: &GuestLaunch,
        emitter: &'a mut Emitter<W>,
    ) -> crate::failures::Result<Self> {
        let group = crate::fabric_consistency::raft::tests::active_group();
        let reopen_term = (launch.mode == GuestMode::Recover).then(|| node.service.state().current_term);
        let workload = Workload::new(input, &node.service.state().node_id)?;
        let mut exporter = Exporter::new(input, launch, &group)?;
        if reopen_term.is_some() {
            exporter.resume_after_recovery(node.service.ports().application.handler().applied_request_refs.len());
        }
        Ok(Self {
            exporter,
            workload,
            node,
            emitter,
            reopen_term,
            leader_term: None,
            denied: 0,
        })
    }

    /// Run until the deadline and return whether this participant completed its workload share.
    // r[impl molten.testing.chaoscontrol_smr_profile]
    pub(super) async fn run(mut self, run_for: std::time::Duration) -> crate::failures::Result<bool> {
        let listener = self
            .node
            .listener
            .take()
            .ok_or_else(|| crate::failures::Failure::invalid_harness("guest listener is absent"))?;
        let mut ingress = ReplicaIngressPump::spawn(listener, ReplicaIngressConfig {
            session_ref: self.node.session_ref.clone(),
            accept_timeout: std::time::Duration::from_secs(CHILD_TIMEOUT_SECONDS),
            event_capacity: INGRESS_EVENT_CAPACITY,
            delivery_limit: INGRESS_DELIVERY_LIMIT,
            delivery_window: INGRESS_DELIVERY_WINDOW,
        })?;
        let startup = self.node.service.startup_observations().to_vec();
        self.export(&startup)?;
        if self.reopen_term.is_none() && self.workload.is_client() {
            let timer_ref = self.node.service.state().active_election_timer_ref.clone();
            self.turn(ReplicaEvent::ElectionTimeout { timer_ref }).await?;
        }
        let deadline = tokio::time::sleep(run_for);
        tokio::pin!(deadline);
        for _event in 0..event_bound() {
            let event = tokio::select! {
                event = self.node.service.receive_event() => event?,
                received = ingress.next() => received?.event,
                () = &mut deadline => break,
            };
            self.turn(event).await?;
            if let Some(event) = self.workload.next_event(self.node.service.state()) {
                self.turn(event).await?;
            }
            while self.node._control_receiver.try_recv().is_ok() {}
        }
        let (listener, abandoned_sessions) = ingress.shutdown_counting_abandoned().await;
        self.finish(listener, abandoned_sessions).await
    }

    async fn turn(&mut self, event: ReplicaEvent) -> crate::failures::Result<()> {
        match self.node.service.handle_event(event).await {
            ReplicaExecutionOutcome::Applied(applied) => self.observe(&applied)?,
            ReplicaExecutionOutcome::Denied { .. } => self.denied += 1,
            ReplicaExecutionOutcome::Failed(failed) => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "guest effect {} failed: {}",
                    failed.failed_kind.as_str(),
                    failed.diagnostic
                )));
            }
        }
        self.observe_role()
    }

    fn observe(&mut self, applied: &ExecutedReplicaTransition) -> crate::failures::Result<()> {
        let term = applied.next.current_term;
        if !applied.transport_failures.is_empty() {
            let failures = u64::try_from(applied.transport_failures.len()).unwrap_or(u64::MAX);
            self.emitter.emit(&GuestRecord::TransportLoss { term, failures })?;
        }
        if applied.observations.iter().any(|observation| observation.kind == ReplicaEffectKind::ReadOutcome) {
            self.workload.observe_read();
            let request_ref = self.workload.read_ref().to_string();
            self.emitter.emit(&GuestRecord::Read { request_ref, term })?;
        }
        self.export(&applied.observations)
    }

    fn export(&mut self, observations: &[ReplicaEffectObservation]) -> crate::failures::Result<()> {
        let applied = &self.node.service.ports().application.handler().applied_request_refs;
        for record in self.exporter.export(applied, observations, &self.workload)? {
            self.emitter.emit(&record)?;
        }
        Ok(())
    }

    fn observe_role(&mut self) -> crate::failures::Result<()> {
        let state = self.node.service.state();
        let term = state.current_term;
        if state.role == ReplicaRole::Leader && self.leader_term != Some(term) {
            self.leader_term = Some(term);
            self.emitter.emit(&GuestRecord::Leader { term })?;
        }
        if let Some(reopen_term) = self.reopen_term
            && term > reopen_term
            && state.rejoin == ReplicaRejoin::Voter
        {
            self.reopen_term = None;
            self.emitter.emit(&GuestRecord::Horizon { reopen_term, term })?;
        }
        Ok(())
    }

    /// Tear down without panicking: a failed ingress shutdown or listener drain is recorded in the
    /// terminal record (`listener_cleanup: failed`) and returned as a runtime failure (exit 4).
    /// Sessions that shutdown cancelled mid-exchange are reported as `abandoned_sessions`.
    async fn finish(
        mut self,
        listener: crate::failures::Result<crate::fabric_transport::Listener>,
        abandoned_sessions: u64,
    ) -> crate::failures::Result<bool> {
        let state = self.node.service.state();
        let (term, commit_index, last_applied) = (state.current_term, state.commit_index, state.last_applied);
        let role = state.role.as_str().to_string();
        let applied = &self.node.service.ports().application.handler().applied_request_refs;
        let is_complete = self.workload.is_complete(applied) && self.reopen_term.is_none();
        let teardown = match listener {
            Ok(listener) => {
                self.node.listener = Some(listener);
                crate::fabric_consistency::raft::live_cluster::setup::try_close_node(self.node)
                    .await
                    .map(|_cleanup| ())
            }
            Err(error) => Err(error),
        };
        self.emitter.emit(&GuestRecord::Terminal {
            status: if is_complete { "complete" } else { "incomplete" }.to_string(),
            exported: self.exporter.exported(),
            dropped: 0,
            denied: self.denied,
            term,
            commit_index,
            last_applied,
            role,
            listener_cleanup: if teardown.is_ok() { "clean" } else { "failed" }.to_string(),
            abandoned_sessions,
        })?;
        teardown.map(|()| is_complete)
    }
}
