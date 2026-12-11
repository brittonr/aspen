//! Settling the leader's attempts: acknowledgements into the attempt collector, a fast commit once
//! the stable-view decision allows it, and convergence of both paths through the session-keyed
//! delivery ledger, so the extension sees each operation's commit exactly once whichever path
//! committed it first.

type Ack = molten_fastpath_core::acceleration::accept::PositionedAcknowledgement;
type Canonical = molten_fastpath_core::acceleration::tether::CanonicalOperation;
type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type PathResult = molten_fastpath_core::acceleration::tether::PathResult;
type Decision = molten_fastpath_core::quorate::StableViewDecision;
type Observation = molten_fastpath_core::acceleration::muster::AckObservation;
type FastOutcome = molten_fastpath_core::acceleration::helm::gauge::FastOutcome;

impl<D: super::super::AcceptanceDurability, B: super::super::ProposalBuffer, R: super::super::FastPathRouter>
    super::super::FastPathNode<D, B, R>
{
    /// Record one replica's acknowledgement. An acknowledgement of another view stays in the
    /// collector, so the attempt falls back on the mixed view instead of counting it.
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub(in super::super) fn on_acknowledgement(&mut self, acknowledgement: Ack) {
        let Ok(request_ref) = super::super::super::request_ref(&acknowledgement.acknowledgement.operation) else {
            return;
        };
        let Some(attempt) = self.lead.as_mut().and_then(|lead| lead.attempts.get_mut(&request_ref)) else {
            self.counters.frames_rejected = self.counters.frames_rejected.saturating_add(1);
            return;
        };
        match attempt.collector.observe_ack(acknowledgement) {
            Ok(Observation::Recorded) => attempt.acknowledged = attempt.acknowledged.saturating_add(1),
            Ok(Observation::Duplicate) => return,
            Err(_) => {
                self.counters.frames_rejected = self.counters.frames_rejected.saturating_add(1);
                return;
            }
        }
        self.decide_attempt(&request_ref);
    }

    /// Commit fast once the collector decides so; once every replica has answered without a fast
    /// commit, record the fallback and leave the operation to the original path.
    pub(in super::super) fn decide_attempt(&mut self, request_ref: &str) {
        let quorums = self.config.quorums;
        let Some(attempt) = self.lead.as_ref().and_then(|lead| lead.attempts.get(request_ref)) else {
            return;
        };
        let decision = attempt.collector.decide(quorums);
        let commit = attempt.collector.fast_commit(quorums);
        let is_complete = attempt.acknowledged >= self.config.voters.len();
        let result = attempt.collector.fast_result(&decision);
        let bound = attempt.collector.bound().clone();
        match (commit, decision) {
            (Some(commit), _) => self.commit_fast(request_ref, &bound, &result, commit.position),
            (None, Decision::Fallback(reason)) if is_complete => {
                let is_conflict = reason == molten_fastpath_core::quorate::FallbackReason::Conflict;
                let outcome = if is_conflict {
                    FastOutcome::Conflict
                } else {
                    FastOutcome::Fallback
                };
                self.observe_attempt(request_ref, outcome);
                self.count_fallback(super::super::FallbackClass::Attempt(reason));
                self.end_attempt(request_ref);
            }
            _ => {}
        }
    }

    pub(in super::super) fn end_attempt(&mut self, request_ref: &str) {
        if let Some(lead) = self.lead.as_mut() {
            lead.attempts.remove(request_ref);
        }
    }

    fn converge(&mut self, bound: &Canonical, result: &PathResult) {
        match molten_fastpath_core::acceleration::tether::converge_path_result(&mut self.delivered, bound, result) {
            Ok(Some(delivery)) => self.effects.push(super::super::NodeEffect::Deliver(delivery)),
            Ok(None) => self.counters.duplicates_suppressed = self.counters.duplicates_suppressed.saturating_add(1),
            Err(_) => self.set_fault(super::super::NodeFault::Ledger),
        }
    }

    fn commit_fast(&mut self, request_ref: &str, bound: &Canonical, result: &PathResult, position: usize) {
        let Ok(position) = u64::try_from(position) else {
            return self.set_fault(super::super::NodeFault::Ledger);
        };
        self.observe_attempt(request_ref, FastOutcome::Committed);
        self.end_attempt(request_ref);
        if let Err(issue) = self.gate.record_fast_commit(&bound.identity) {
            return self.set_fault(super::super::NodeFault::Recovery(issue));
        }
        self.counters.fast_commits = self.counters.fast_commits.saturating_add(1);
        self.tally.first = Some(self.tally.first.map_or(position, |first| first.min(position)));
        self.tally.last = self.tally.last.max(position);
        self.tally.fast_committed = self.tally.fast_committed.saturating_add(1);
        self.converge(bound, result);
    }

    /// Converge the original path's commit of `request_ref`: delivered unless the fast path
    /// already delivered it. A submission past the tracking bound never had a fast path, so it is
    /// delivered directly, without growing the session ledger.
    // r[impl molten.consensus.fast_path_acceleration.dual_path]
    pub(in super::super) fn deliver_original(&mut self, request_ref: &str) {
        let Some(waiter) = self.lead.as_mut().and_then(|lead| lead.waiting.remove(request_ref)) else {
            return;
        };
        self.observe_attempt(request_ref, FastOutcome::Fallback);
        self.end_attempt(request_ref);
        self.observe_path(request_ref, super::super::PathOutcome::Original);
        self.counters.original_commits = self.counters.original_commits.saturating_add(1);
        if waiter.is_original_only {
            let delivery = molten_fastpath_core::acceleration::tether::ExtensionDelivery {
                operation: waiter.bound.identity,
                outcome: Outcome::Committed,
            };
            return self.effects.push(super::super::NodeEffect::Deliver(delivery));
        }
        let result = PathResult {
            submission: waiter.original,
            outcome: Outcome::Committed,
        };
        self.converge(&waiter.bound, &result);
    }

    /// Fail closed to the original path past the tracking bound: the submission goes to the base
    /// engine alone, with no durable fast acceptance, fan-out, or attempt, and is delivered once
    /// the base log commits it.
    // r[impl molten.consensus.fast_path_acceleration.dual_path]
    pub(in super::super) fn bypass(
        &mut self,
        request_ref: String,
        operation: super::super::Operation,
        command: &super::super::Command,
    ) {
        self.wait_for(&request_ref, &operation, true);
        self.count_fallback(super::super::FallbackClass::ResourceExhausted);
        self.counters.original_only = self.counters.original_only.saturating_add(1);
        self.effects.push(super::super::NodeEffect::Propose(super::super::super::BaseProposal {
            request_ref,
            command_ref: operation.command_ref,
            command_schema_ref: command.command_schema_ref.clone(),
        }));
    }

    /// What the base replica did with a released proposal: a refusal makes the submission
    /// retryable, and a request the base engine already committed converges as committed.
    pub fn on_proposal_receipt(&mut self, request_ref: &str, receipt: super::super::super::ProposalReceipt) {
        match receipt {
            super::super::super::ProposalReceipt::Appended => {}
            super::super::super::ProposalReceipt::AlreadyCommitted => self.observe_already_committed(request_ref),
            super::super::super::ProposalReceipt::Rejected => {
                let waiter = self.lead.as_mut().and_then(|lead| lead.waiting.remove(request_ref));
                if let Some(waiter) = waiter {
                    self.end_attempt(request_ref);
                    self.refuse(waiter.bound.identity, Outcome::Retryable);
                }
            }
        }
    }
}
