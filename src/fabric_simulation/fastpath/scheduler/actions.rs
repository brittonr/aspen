//! Executing a selected choice: deliveries, timers, submissions, storage completions, and faults.
//!
//! A crash loses every volatile field and every unflushed write; a restart rebuilds the Raft
//! follower and the acceptance log from durable state alone and republishes a pending report.

impl super::super::model::cluster::FastPathWorld {
    pub(in super::super) fn apply(
        &mut self,
        action: super::super::scheduler::choices::Action,
    ) -> crate::failures::Result<()> {
        match action {
            super::super::scheduler::choices::Action::Deliver(id) => self.deliver(id),
            super::super::scheduler::choices::Action::Drop(id) => {
                self.budget.drops = self.budget.drops.saturating_sub(1);
                self.frames.remove(&id);
                Ok(())
            }
            super::super::scheduler::choices::Action::Duplicate(id) => {
                self.budget.duplicates = self.budget.duplicates.saturating_sub(1);
                match self.frames.get(&id).cloned() {
                    Some(frame) => self.dispatch(frame),
                    None => Ok(()),
                }
            }
            super::super::scheduler::choices::Action::ElectionTimeout(node) => {
                self.spend_election_timeout();
                self.fire_election_timer(node);
                Ok(())
            }
            super::super::scheduler::choices::Action::Depose(node) => {
                self.spend_election_timeout();
                self.cut_off_every_leader();
                self.lapse_every_follower();
                self.fire_election_timer(node);
                self.complete_pre_vote_round(node)
            }
            super::super::scheduler::choices::Action::LapseLeaderContact(node) => {
                self.raft_event(node, molten_raft_core::model::ReplicaEvent::LeaderContactLapsed);
                Ok(())
            }
            super::super::scheduler::choices::Action::Heartbeat(node) => {
                self.budget.heartbeats = self.budget.heartbeats.saturating_sub(1);
                self.raft_event(node, molten_raft_core::model::ReplicaEvent::HeartbeatTimeout);
                Ok(())
            }
            super::super::scheduler::choices::Action::Submit(operation) => {
                self.submitted.insert(operation);
                for to in 0..self.nodes.len() {
                    self.send(
                        super::super::model::wire::CLIENT,
                        to,
                        super::super::model::wire::Payload::Request(operation),
                    );
                }
                Ok(())
            }
            super::super::scheduler::choices::Action::Persist(node) => {
                self.persist(node);
                Ok(())
            }
            super::super::scheduler::choices::Action::Acknowledge(node) => {
                self.acknowledge(node);
                Ok(())
            }
            super::super::scheduler::choices::Action::Flush(node) => {
                self.flush(node);
                Ok(())
            }
            fault => self.apply_fault(fault),
        }
    }

    fn apply_fault(&mut self, action: super::super::scheduler::choices::Action) -> crate::failures::Result<()> {
        match action {
            super::super::scheduler::choices::Action::Crash(node) => self.crash(node),
            super::super::scheduler::choices::Action::Restart(node) => return self.restart(node),
            super::super::scheduler::choices::Action::Isolate(node) => {
                self.budget.partitions = self.budget.partitions.saturating_sub(1);
                self.isolated = Some(node);
            }
            super::super::scheduler::choices::Action::Heal => self.isolated = None,
            super::super::scheduler::choices::Action::ExhaustStorage(node) => {
                self.budget.storage_exhaustions = self.budget.storage_exhaustions.saturating_sub(1);
                self.nodes[node].staged = None;
                self.count("storage-exhausted");
                self.advance_pipeline(node);
            }
            super::super::scheduler::choices::Action::Cancel(operation) => {
                self.budget.cancellations = self.budget.cancellations.saturating_sub(1);
                self.cancelled.insert(operation);
                self.frames
                    .retain(|_, frame| frame.payload != super::super::model::wire::Payload::Request(operation));
                for node in &mut self.nodes {
                    node.inbox.retain(|queued| *queued != operation);
                }
            }
            super::super::scheduler::choices::Action::Drain(node) => {
                self.budget.drains = self.budget.drains.saturating_sub(1);
                self.raft_event(node, molten_raft_core::model::ReplicaEvent::BeginDrain);
                self.retire_coordinator(node);
                self.nodes[node].is_draining = true;
                self.nodes[node].inbox.clear();
                self.frames.retain(|_, frame| frame.to != node);
            }
            super::super::scheduler::choices::Action::Deliver(_)
            | super::super::scheduler::choices::Action::Drop(_)
            | super::super::scheduler::choices::Action::Duplicate(_)
            | super::super::scheduler::choices::Action::ElectionTimeout(_)
            | super::super::scheduler::choices::Action::Depose(_)
            | super::super::scheduler::choices::Action::LapseLeaderContact(_)
            | super::super::scheduler::choices::Action::Heartbeat(_)
            | super::super::scheduler::choices::Action::Submit(_)
            | super::super::scheduler::choices::Action::Persist(_)
            | super::super::scheduler::choices::Action::Acknowledge(_)
            | super::super::scheduler::choices::Action::Flush(_) => {}
        }
        Ok(())
    }

    /// A timer fired while something is in flight or someone leads spends the election budget.
    fn spend_election_timeout(&mut self) {
        if !self.is_idle_and_leaderless() {
            self.budget.election_timeouts = self.budget.election_timeouts.saturating_sub(1);
        }
    }

    fn fire_election_timer(&mut self, node: usize) {
        let timer_ref = self.nodes[node].raft.active_election_timer_ref.clone();
        self.raft_event(node, molten_raft_core::model::ReplicaEvent::ElectionTimeout { timer_ref });
    }

    /// Every active leader's heartbeat timer fires, through the kernel, until it has been cut off
    /// from a quorum for one election timeout: no acknowledgement reaches it in that window. What
    /// it sends meanwhile stays in flight, delayed past the window, for the scheduler to
    /// deliver, drop or duplicate later.
    fn cut_off_every_leader(&mut self) {
        let leaders: Vec<usize> = (0..self.nodes.len())
            .filter(|index| {
                let node = &self.nodes[*index];
                node.is_up && !node.is_draining && node.raft.role == molten_raft_core::model::ReplicaRole::Leader
            })
            .collect();
        for leader in leaders {
            let window = molten_raft_core::transition::acknowledgement_window(&self.nodes[leader].raft.profile);
            for _ in 0..=window {
                if crate::fabric_consistency::raft::is_cut_off_leader(&self.nodes[leader].raft) {
                    break;
                }
                self.raft_event(leader, molten_raft_core::model::ReplicaEvent::HeartbeatTimeout);
            }
        }
    }

    /// Every active follower that still holds its leader contact loses it.
    fn lapse_every_follower(&mut self) {
        let holding: Vec<usize> = (0..self.nodes.len())
            .filter(|index| {
                let node = &self.nodes[*index];
                let is_follower = node.raft.role != molten_raft_core::model::ReplicaRole::Leader;
                node.is_up && !node.is_draining && is_follower && node.raft.is_leader_contact_fresh
            })
            .collect();
        for follower in holding {
            self.raft_event(follower, molten_raft_core::model::ReplicaEvent::LeaderContactLapsed);
        }
    }

    /// The leader stays silent while `node`'s pre-vote round runs: every pre-vote `node` sent and
    /// then every answer to it arrive, unless the partition holds them back. A quorum of grants
    /// starts the real election, whose votes are delivered like any other frames.
    fn complete_pre_vote_round(&mut self, node: usize) -> crate::failures::Result<()> {
        self.deliver_every(|frame| frame.from == node && is_pre_vote(frame))?;
        self.deliver_every(|frame| frame.to == node && is_pre_vote_answer(frame))
    }

    /// Deliver every frame in flight that `selects` picks and the partition does not hold back.
    fn deliver_every(
        &mut self,
        selects: impl Fn(&super::super::model::wire::Frame) -> bool,
    ) -> crate::failures::Result<()> {
        let ids: Vec<u64> = self
            .frames
            .iter()
            .filter(|(_, frame)| selects(frame) && !self.is_partitioned(frame))
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            self.deliver(id)?;
        }
        Ok(())
    }

    fn deliver(&mut self, id: u64) -> crate::failures::Result<()> {
        match self.frames.remove(&id) {
            Some(frame) => self.dispatch(frame),
            None => Ok(()),
        }
    }

    fn dispatch(&mut self, frame: super::super::model::wire::Frame) -> crate::failures::Result<()> {
        let super::super::model::wire::Frame { from, to, payload } = frame;
        if !self.nodes[to].is_up || self.nodes[to].is_draining {
            return Ok(());
        }
        match payload {
            super::super::model::wire::Payload::Raft(envelope) => {
                self.raft_event(to, molten_raft_core::model::ReplicaEvent::Message { envelope: *envelope })
            }
            super::super::model::wire::Payload::Request(operation) => self.receive_request(to, operation),
            super::super::model::wire::Payload::Acknowledgement(acknowledgement) => {
                self.observe_acknowledgement(to, *acknowledgement)
            }
            super::super::model::wire::Payload::Report(report) => self.receive_report(to, *report),
            super::super::model::wire::Payload::Install { view, recovered } => {
                self.install_view(to, from, view, &recovered)
            }
        }
        Ok(())
    }

    fn crash(&mut self, node: usize) {
        self.budget.crashes = self.budget.crashes.saturating_sub(1);
        self.retire_coordinator(node);
        self.nodes[node].crash();
        self.frames.retain(|_, frame| frame.to != node);
    }

    fn restart(&mut self, node: usize) -> crate::failures::Result<()> {
        let raft = super::super::model::membership::restarted(&self.nodes[node].raft)?;
        let replica = &mut self.nodes[node];
        replica.raft = raft;
        replica.restore_log().map_err(super::super::protocol::replica::acceptance_failure)?;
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

fn is_pre_vote(frame: &super::super::model::wire::Frame) -> bool {
    matches!(&frame.payload, super::super::model::wire::Payload::Raft(envelope)
        if matches!(envelope.message, molten_raft_core::model::Message::PreVote { .. }))
}

fn is_pre_vote_answer(frame: &super::super::model::wire::Frame) -> bool {
    matches!(&frame.payload, super::super::model::wire::Payload::Raft(envelope)
        if matches!(envelope.message, molten_raft_core::model::Message::PreVoteResponse { .. }))
}
