//! Executing a selected choice: deliveries, timers, submissions, storage completions, and faults.
//!
//! A crash loses every volatile field and every unflushed write; a restart rebuilds the Raft
//! follower and the acceptance log from durable state alone and republishes a pending report.

impl super::cluster::FastPathWorld {
    pub(super) fn apply(&mut self, action: super::choices::Action) -> crate::error::Result<()> {
        match action {
            super::choices::Action::Deliver(id) => self.deliver(id),
            super::choices::Action::Drop(id) => {
                self.budget.drops = self.budget.drops.saturating_sub(1);
                self.frames.remove(&id);
                Ok(())
            }
            super::choices::Action::Duplicate(id) => {
                self.budget.duplicates = self.budget.duplicates.saturating_sub(1);
                match self.frames.get(&id).cloned() {
                    Some(frame) => self.dispatch(frame),
                    None => Ok(()),
                }
            }
            super::choices::Action::ElectionTimeout(node) => {
                if !self.is_idle_and_leaderless() {
                    self.budget.election_timeouts = self.budget.election_timeouts.saturating_sub(1);
                }
                let timer_ref = self.nodes[node].raft.active_election_timer_ref.clone();
                self.raft_event(node, molten_raft_core::model::ReplicaEvent::ElectionTimeout { timer_ref });
                Ok(())
            }
            super::choices::Action::Heartbeat(node) => {
                self.budget.heartbeats = self.budget.heartbeats.saturating_sub(1);
                self.raft_event(node, molten_raft_core::model::ReplicaEvent::HeartbeatTimeout);
                Ok(())
            }
            super::choices::Action::Submit(operation) => {
                self.submitted.insert(operation);
                for to in 0..self.nodes.len() {
                    self.send(super::wire::CLIENT, to, super::wire::Payload::Request(operation));
                }
                Ok(())
            }
            super::choices::Action::Persist(node) => {
                self.persist(node);
                Ok(())
            }
            super::choices::Action::Acknowledge(node) => {
                self.acknowledge(node);
                Ok(())
            }
            super::choices::Action::Flush(node) => {
                self.flush(node);
                Ok(())
            }
            fault => self.apply_fault(fault),
        }
    }

    fn apply_fault(&mut self, action: super::choices::Action) -> crate::error::Result<()> {
        match action {
            super::choices::Action::Crash(node) => self.crash(node),
            super::choices::Action::Restart(node) => return self.restart(node),
            super::choices::Action::Isolate(node) => {
                self.budget.partitions = self.budget.partitions.saturating_sub(1);
                self.isolated = Some(node);
            }
            super::choices::Action::Heal => self.isolated = None,
            super::choices::Action::ExhaustStorage(node) => {
                self.budget.storage_exhaustions = self.budget.storage_exhaustions.saturating_sub(1);
                self.nodes[node].staged = None;
                self.count("storage-exhausted");
                self.advance_pipeline(node);
            }
            super::choices::Action::Cancel(operation) => {
                self.budget.cancellations = self.budget.cancellations.saturating_sub(1);
                self.cancelled.insert(operation);
                self.frames.retain(|_, frame| frame.payload != super::wire::Payload::Request(operation));
                for node in &mut self.nodes {
                    node.inbox.retain(|queued| *queued != operation);
                }
            }
            super::choices::Action::Drain(node) => {
                self.budget.drains = self.budget.drains.saturating_sub(1);
                self.raft_event(node, molten_raft_core::model::ReplicaEvent::BeginDrain);
                self.retire_coordinator(node);
                self.nodes[node].is_draining = true;
                self.nodes[node].inbox.clear();
                self.frames.retain(|_, frame| frame.to != node);
            }
            super::choices::Action::Deliver(_)
            | super::choices::Action::Drop(_)
            | super::choices::Action::Duplicate(_)
            | super::choices::Action::ElectionTimeout(_)
            | super::choices::Action::Heartbeat(_)
            | super::choices::Action::Submit(_)
            | super::choices::Action::Persist(_)
            | super::choices::Action::Acknowledge(_)
            | super::choices::Action::Flush(_) => {}
        }
        Ok(())
    }

    fn deliver(&mut self, id: u64) -> crate::error::Result<()> {
        match self.frames.remove(&id) {
            Some(frame) => self.dispatch(frame),
            None => Ok(()),
        }
    }

    fn dispatch(&mut self, frame: super::wire::Frame) -> crate::error::Result<()> {
        let super::wire::Frame { from, to, payload } = frame;
        if !self.nodes[to].is_up || self.nodes[to].is_draining {
            return Ok(());
        }
        match payload {
            super::wire::Payload::Raft(envelope) => {
                self.raft_event(to, molten_raft_core::model::ReplicaEvent::Message { envelope: *envelope })
            }
            super::wire::Payload::Request(operation) => self.receive_request(to, operation),
            super::wire::Payload::Acknowledgement(acknowledgement) => {
                self.observe_acknowledgement(to, *acknowledgement)
            }
            super::wire::Payload::Report(report) => self.receive_report(to, *report),
            super::wire::Payload::Install { view, recovered } => self.install_view(to, from, view, &recovered),
        }
        Ok(())
    }

    fn crash(&mut self, node: usize) {
        self.budget.crashes = self.budget.crashes.saturating_sub(1);
        self.retire_coordinator(node);
        self.nodes[node].crash();
        self.frames.retain(|_, frame| frame.to != node);
    }

    fn restart(&mut self, node: usize) -> crate::error::Result<()> {
        let raft = super::membership::restarted(&self.nodes[node].raft)?;
        let replica = &mut self.nodes[node];
        replica.raft = raft;
        replica.restore_log().map_err(super::replica::acceptance_failure)?;
        replica.is_up = true;
        replica.incarnation = replica.incarnation.saturating_add(1);
        if let Some(view) = replica.durable.paused_view {
            let report = molten_fastpath_core::acceleration::recover::RecoveryReport {
                replica_id: replica.id.clone(),
                base_view: view,
                accepted: replica.log.accepted(),
            };
            self.publish_report(node, report);
        }
        self.after_raft_step(node);
        Ok(())
    }
}
