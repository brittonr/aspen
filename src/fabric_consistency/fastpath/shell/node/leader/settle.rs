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

/// Record one replica's acknowledgement. An acknowledgement of another view stays in the
/// collector, so the attempt falls back on the mixed view instead of counting it.
// r[impl molten.consensus.fast_path_acceleration.recovery]
pub(in super::super) fn on_acknowledgement<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &mut super::super::FastPathReplica<D, B, R>,
    acknowledgement: Ack,
) {
    let Ok(request_ref) = super::super::super::request_ref(&acknowledgement.acknowledgement.operation) else {
        return;
    };
    let Some(attempt) = node.lead.as_mut().and_then(|lead| lead.attempts.get_mut(&request_ref)) else {
        node.counters.frames_rejected = node.counters.frames_rejected.saturating_add(1);
        return;
    };
    match attempt.collector.observe_ack(acknowledgement) {
        Ok(Observation::Recorded) => attempt.acknowledged = attempt.acknowledged.saturating_add(1),
        Ok(Observation::Duplicate) => return,
        Err(_) => {
            node.counters.frames_rejected = node.counters.frames_rejected.saturating_add(1);
            return;
        }
    }
    decide_attempt(node, &request_ref);
}

/// Commit fast once the collector decides so; once every replica has answered without a fast
/// commit, record the fallback and leave the operation to the original path.
pub(in super::super) fn decide_attempt<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &mut super::super::FastPathReplica<D, B, R>,
    request_ref: &str,
) {
    let quorums = node.config.quorums;
    let Some(attempt) = node.lead.as_ref().and_then(|lead| lead.attempts.get(request_ref)) else {
        return;
    };
    let decision = attempt.collector.decide(quorums);
    let commit = attempt.collector.fast_commit(quorums);
    let is_complete = attempt.acknowledged >= node.config.voters.len();
    let result = attempt.collector.fast_result(&decision);
    let bound = attempt.collector.bound().clone();
    debug_assert!(!request_ref.is_empty());
    debug_assert!(!node.config.voters.is_empty());
    match (commit, decision) {
        (Some(commit), _) => commit_fast(node, request_ref, &bound, &result, commit.position),
        (None, Decision::Fallback(reason)) if is_complete => {
            let is_conflict = reason == molten_fastpath_core::quorate::FallbackReason::Conflict;
            let outcome = if is_conflict {
                FastOutcome::Conflict
            } else {
                FastOutcome::Fallback
            };
            node.observe_attempt(request_ref, outcome);
            node.count_fallback(super::super::FallbackClass::Attempt(reason));
            end_attempt(node, request_ref);
        }
        _ => {}
    }
}

pub(in super::super) fn end_attempt<D, B, R>(node: &mut super::super::FastPathReplica<D, B, R>, request_ref: &str) {
    if let Some(lead) = node.lead.as_mut() {
        lead.attempts.remove(request_ref);
    }
}

fn converge<D: super::super::AcceptanceDurability, B: super::super::ProposalBuffer, R: super::super::FastPathRouter>(
    node: &mut super::super::FastPathReplica<D, B, R>,
    bound: &Canonical,
    result: &PathResult,
) {
    match molten_fastpath_core::acceleration::tether::converge_path_result(&mut node.delivered, bound, result) {
        Ok(Some(delivery)) => node.effects.push(super::super::FastPathEffect::Deliver(delivery)),
        Ok(None) => node.counters.duplicates_suppressed = node.counters.duplicates_suppressed.saturating_add(1),
        Err(_) => node.set_fault(super::super::FastPathFault::Ledger),
    }
}

fn commit_fast<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &mut super::super::FastPathReplica<D, B, R>,
    request_ref: &str,
    bound: &Canonical,
    result: &PathResult,
    position: usize,
) {
    let Ok(position) = u64::try_from(position) else {
        return node.set_fault(super::super::FastPathFault::Ledger);
    };
    node.observe_attempt(request_ref, FastOutcome::Committed);
    end_attempt(node, request_ref);
    if let Err(issue) = node.gate.record_fast_commit(&bound.identity) {
        return node.set_fault(super::super::FastPathFault::Recovery(issue));
    }
    node.counters.fast_commits = node.counters.fast_commits.saturating_add(1);
    node.tally.first = Some(node.tally.first.map_or(position, |first| first.min(position)));
    node.tally.last = node.tally.last.max(position);
    node.tally.fast_committed = node.tally.fast_committed.saturating_add(1);
    converge(node, bound, result);
}

/// Converge the original path's commit of `request_ref`: delivered unless the fast path
/// already delivered it. A submission past the tracking bound never had a fast path, so it is
/// delivered directly, without growing the session ledger.
// r[impl molten.consensus.fast_path_acceleration.dual_path]
pub(in super::super) fn deliver_original<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &mut super::super::FastPathReplica<D, B, R>,
    request_ref: &str,
) {
    let Some(waiter) = node.lead.as_mut().and_then(|lead| lead.waiting.remove(request_ref)) else {
        return;
    };
    node.observe_attempt(request_ref, FastOutcome::Fallback);
    end_attempt(node, request_ref);
    node.observe_path(request_ref, super::super::PathOutcome::Original);
    node.counters.original_commits = node.counters.original_commits.saturating_add(1);
    if waiter.is_original_only {
        let delivery = molten_fastpath_core::acceleration::tether::ExtensionDelivery {
            operation: waiter.bound.identity,
            outcome: Outcome::Committed,
        };
        return node.effects.push(super::super::FastPathEffect::Deliver(delivery));
    }
    let result = PathResult {
        submission: waiter.original,
        outcome: Outcome::Committed,
    };
    debug_assert!(!waiter.is_original_only);
    debug_assert!(!request_ref.is_empty());
    converge(node, &waiter.bound, &result);
}

/// Fail closed to the original path past the tracking bound: the submission goes to the base
/// engine alone, with no durable fast acceptance, fan-out, or attempt, and is delivered once
/// the base log commits it.
// r[impl molten.consensus.fast_path_acceleration.dual_path]
pub(in super::super) fn bypass<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &mut super::super::FastPathReplica<D, B, R>,
    request_ref: String,
    operation: super::super::Operation,
    command: &super::super::Command,
) {
    super::lead::wait_for(node, &request_ref, &operation, true);
    node.count_fallback(super::super::FallbackClass::ResourceExhausted);
    node.counters.original_only = node.counters.original_only.saturating_add(1);
    node.effects.push(super::super::FastPathEffect::Propose(super::super::super::OriginProposal {
        request_ref,
        command_ref: operation.command_ref,
        command_schema_ref: command.command_schema_ref.clone(),
    }));
}

/// What the base replica did with a released proposal: a refusal makes the submission
/// retryable, and a request the base engine already committed converges as committed.
pub(in super::super) fn on_proposal_receipt<
    D: super::super::AcceptanceDurability,
    B: super::super::ProposalBuffer,
    R: super::super::FastPathRouter,
>(
    node: &mut super::super::FastPathReplica<D, B, R>,
    request_ref: &str,
    receipt: super::super::super::ProposalReceipt,
) {
    match receipt {
        super::super::super::ProposalReceipt::Appended => {}
        super::super::super::ProposalReceipt::AlreadyCommitted => node.observe_already_committed(request_ref),
        super::super::super::ProposalReceipt::Rejected => {
            let waiter = node.lead.as_mut().and_then(|lead| lead.waiting.remove(request_ref));
            if let Some(waiter) = waiter {
                end_attempt(node, request_ref);
                super::lead::refuse(node, waiter.bound.identity, Outcome::Retryable);
            }
        }
    }
}
