//! One bounded turn of the fast-path service: client submissions, delivered frames, the base
//! replica's new state, and every effect the node answers with, executed in order. Base proposals
//! go to the replica exactly as the node releases them. Each measured outcome reaches the routing
//! port as its effect runs, and the turn ends with a health and resource sample when one is due,
//! all stamped by the time port.

type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type State = crate::fabric_consistency::raft::ReplicaState;

const MAX_EFFECT_ROUNDS: usize = 64;
const MAX_FRAMES_PER_STEP: usize = 256;

impl<T: super::FastPathTransport, R: super::FastPathRouter, B: super::ProposalBuffer> super::FastPathRuntime<T, R, B> {
    /// One bounded turn of the service. An error is a failed shell: its supervisor stops it and
    /// the service carries on as the original path. The routing port first moves to the time
    /// port's current tick, so every routing decision of the turn judges staleness at now.
    pub async fn step<P: super::BaseReplica>(&mut self, replica: &mut P) -> crate::failures::Result<()> {
        match self.active.as_mut() {
            Some(active) => active.node.observe_telemetry(self.telemetry.tick(), &[]),
            None => self.observe_inactive(replica.base_state()),
        }
        self.take_submissions(replica).await;
        match self.active.as_mut() {
            Some(active) => {
                for _ in 0..MAX_FRAMES_PER_STEP {
                    let Some(frame) = active.transport.receive_frame()? else {
                        break;
                    };
                    active.node.on_frame(frame)?;
                }
                let state = replica.base_state();
                let observed = super::observe_origin(state, active.node.observed_index());
                active.node.observe_origin(&observed)?;
                self.base_index = state.commit_index;
                self.base_term = state.current_term;
            }
            None => self.observe_inactive(replica.base_state()),
        }
        self.run_effects(replica).await?;
        self.feed_router();
        debug_assert!(self.base_index <= replica.base_state().commit_index || self.active.is_none());
        debug_assert!(self.base_term <= replica.base_state().current_term || self.active.is_none());
        Ok(())
    }

    async fn take_submissions<P: super::BaseReplica>(&mut self, replica: &mut P) {
        for _ in 0..super::MAX_FAST_PATH_SUBMISSIONS {
            let Ok(submission) = self.submissions.try_recv() else {
                return;
            };
            let Ok(request_ref) = super::request_ref(&submission.operation.operation) else {
                let _refused = submission.reply.send(Outcome::Denied);
                continue;
            };
            if self.is_draining || self.replies.contains_key(&request_ref) {
                let _refused = submission.reply.send(Outcome::Retryable);
                continue;
            }
            self.replies.insert(request_ref.clone(), submission.reply);
            self.telemetry.submitted(&request_ref);
            let super::FastPathOperation {
                operation,
                command,
                fencing_epoch,
            } = submission.operation;
            if let Some(active) = self.active.as_mut() {
                active.node.submit(operation, command, fencing_epoch);
                continue;
            }
            if fencing_epoch != replica.base_state().profile.fencing_epoch {
                self.resolve(&request_ref, Outcome::Denied);
                continue;
            }
            let proposal = super::OriginProposal {
                request_ref: request_ref.clone(),
                command_ref: operation.command_ref,
                command_schema_ref: command.command_schema_ref,
            };
            match replica.propose_base(&proposal).await {
                super::ProposalReceipt::Appended => {}
                super::ProposalReceipt::AlreadyCommitted => self.resolve(&request_ref, Outcome::Committed),
                super::ProposalReceipt::Rejected => self.resolve(&request_ref, Outcome::Retryable),
            }
        }
    }

    /// The original path of an inactive service: a submission commits when the base log does, and
    /// is uncertain once the term that appended it ends uncommitted.
    fn observe_inactive(&mut self, state: &State) {
        let committed: Vec<String> = state
            .log
            .iter()
            .filter(|entry| entry.index > self.base_index && entry.index <= state.commit_index)
            .filter(|entry| self.replies.contains_key(&entry.request_ref))
            .map(|entry| entry.request_ref.clone())
            .collect();
        for request_ref in committed {
            let _measured = self.telemetry.committed_original(&request_ref);
            self.resolve(&request_ref, Outcome::Committed);
        }
        self.base_index = self.base_index.max(state.commit_index);
        if state.current_term > self.base_term {
            self.base_term = state.current_term;
            for (request_ref, reply) in std::mem::take(&mut self.replies) {
                self.telemetry.forget(&request_ref);
                let _uncertain = reply.send(Outcome::Uncertain);
            }
        }
        debug_assert!(self.base_index >= state.commit_index);
        debug_assert!(self.base_term >= state.current_term);
    }

    async fn run_effects<P: super::BaseReplica>(&mut self, replica: &mut P) -> crate::failures::Result<()> {
        for _ in 0..MAX_EFFECT_ROUNDS {
            let effects = self.active.as_mut().map(|active| active.node.drain_effects()).unwrap_or_default();
            if effects.is_empty() {
                break;
            }
            for effect in effects {
                self.execute(effect, replica).await?;
            }
        }
        Ok(())
    }

    /// Hand the routing port a health and resource sample when one is due: healthy while no fault
    /// stopped fast attempts and the proposer promise holds, and the in-flight count capped at its
    /// bound.
    // r[impl molten.consensus.fast_path_acceleration.adaptive_policy]
    fn feed_router(&mut self) {
        let Some(active) = self.active.as_mut() else {
            return;
        };
        let node = &active.node;
        let is_healthy = node.fault().is_none() && !node.is_order_broken();
        let bound = node.config().resources.max_inflight_fast_attempts;
        let inflight = super::capped_inflight(node.inflight_attempts(), bound);
        let observations = self
            .telemetry
            .sample(super::SampleHealth::from(is_healthy), super::InflightLoad { inflight, bound });
        if !observations.is_empty() {
            active.node.observe_telemetry(self.telemetry.tick(), &observations);
        }
    }

    /// Hand the routing port one measured outcome of the leader as soon as it is observed.
    // r[impl molten.consensus.fast_path_acceleration.adaptive_policy]
    fn route_measured(&mut self, observation: &super::PathObservation) {
        let Some(measured) = self.telemetry.observe_path(observation) else {
            return;
        };
        let tick = self.telemetry.tick();
        if let Some(active) = self.active.as_mut() {
            active.node.observe_telemetry(tick, &[measured]);
        }
    }

    async fn execute<P: super::BaseReplica>(
        &mut self,
        effect: super::FastPathEffect,
        replica: &mut P,
    ) -> crate::failures::Result<()> {
        match effect {
            super::FastPathEffect::Send(frame) => {
                if let Some(active) = self.active.as_mut()
                    && active.transport.send_frame(&frame).await.is_err()
                {
                    active.send_failures = active.send_failures.saturating_add(1);
                }
            }
            super::FastPathEffect::Propose(proposal) => {
                let receipt = replica.propose_base(&proposal).await;
                if let Some(active) = self.active.as_mut() {
                    active.node.on_proposal_receipt(&proposal.request_ref, receipt);
                }
            }
            super::FastPathEffect::Deliver(delivery) => {
                let request_ref = super::request_ref(&delivery.operation)?;
                self.resolve(&request_ref, delivery.outcome);
            }
            super::FastPathEffect::Evidence(payload) => {
                self.ledger.append(*payload)?;
            }
            super::FastPathEffect::Observed(observation) => self.route_measured(&observation),
        }
        debug_assert!(self.base_index <= replica.base_state().commit_index || self.active.is_none());
        debug_assert!(self.base_term <= replica.base_state().current_term || self.active.is_none());
        Ok(())
    }
}
