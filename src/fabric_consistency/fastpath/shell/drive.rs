//! One bounded turn of the fast-path service: client submissions, delivered frames, the base
//! replica's new state, and every effect the node answers with, executed in order. Base proposals
//! go to the replica exactly as the node releases them.

type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type State = crate::fabric_consistency::raft::ReplicaState;

const MAX_EFFECT_ROUNDS: usize = 64;
const MAX_FRAMES_PER_STEP: usize = 256;

impl<T: super::FastPathTransport, R: super::FastPathRouter, B: super::ProposalBuffer> super::FastPathService<T, R, B> {
    /// One bounded turn of the service.
    pub async fn step<P: super::BaseReplica>(&mut self, replica: &mut P) -> crate::error::Result<()> {
        if self.active.is_none() {
            self.observe_inactive(replica.base_state());
        }
        self.take_submissions(replica).await;
        match self.active.as_mut() {
            Some(active) => {
                for _ in 0..MAX_FRAMES_PER_STEP {
                    let Some(frame) = active.transport.receive_frame() else {
                        break;
                    };
                    active.node.on_frame(frame)?;
                }
                let observed = super::observe_base(replica.base_state(), active.node.observed_index());
                active.node.observe_base(&observed)?;
            }
            None => self.observe_inactive(replica.base_state()),
        }
        self.run_effects(replica).await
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
            if self.replies.contains_key(&request_ref) {
                let _refused = submission.reply.send(Outcome::Retryable);
                continue;
            }
            self.replies.insert(request_ref.clone(), submission.reply);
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
            let proposal = super::BaseProposal {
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
            .map(|entry| entry.request_ref.clone())
            .collect();
        for request_ref in committed {
            self.resolve(&request_ref, Outcome::Committed);
        }
        self.base_index = self.base_index.max(state.commit_index);
        if state.current_term > self.base_term {
            self.base_term = state.current_term;
            for (_, reply) in std::mem::take(&mut self.replies) {
                let _uncertain = reply.send(Outcome::Uncertain);
            }
        }
    }

    async fn run_effects<P: super::BaseReplica>(&mut self, replica: &mut P) -> crate::error::Result<()> {
        for _ in 0..MAX_EFFECT_ROUNDS {
            let effects = self.active.as_mut().map(|active| active.node.drain_effects()).unwrap_or_default();
            if effects.is_empty() {
                return Ok(());
            }
            for effect in effects {
                self.execute(effect, replica).await?;
            }
        }
        Ok(())
    }

    async fn execute<P: super::BaseReplica>(
        &mut self,
        effect: super::NodeEffect,
        replica: &mut P,
    ) -> crate::error::Result<()> {
        match effect {
            super::NodeEffect::Send(frame) => {
                if let Some(active) = self.active.as_mut()
                    && active.transport.send_frame(&frame).await.is_err()
                {
                    active.send_failures = active.send_failures.saturating_add(1);
                }
            }
            super::NodeEffect::Propose(proposal) => {
                let receipt = replica.propose_base(&proposal).await;
                if let Some(active) = self.active.as_mut() {
                    active.node.on_proposal_receipt(&proposal.request_ref, receipt);
                }
            }
            super::NodeEffect::Deliver(delivery) => {
                let request_ref = super::request_ref(&delivery.operation)?;
                self.resolve(&request_ref, delivery.outcome);
            }
            super::NodeEffect::Evidence(payload) => {
                self.ledger.append(*payload)?;
            }
        }
        Ok(())
    }
}
