//! The leader side of the node. The leader of a term is the one active proposer: every client
//! submission takes the next acceptance position, durably, before it may be proposed, and the base
//! engine receives `Propose` in exactly that order. Each release is checked against the next
//! expected position; a buffer that reorders breaks the term's proposer promise, and every attempt
//! released after that falls back instead of committing fast.

type Ack = molten_fastpath_core::acceleration::accept::PositionedAcknowledgement;
type Submission = molten_fastpath_core::acceleration::tether::PathSubmission;
type Canonical = molten_fastpath_core::acceleration::tether::CanonicalOperation;
type PathKind = molten_fastpath_core::acceleration::tether::PathKind;
type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;
type Delivery = molten_fastpath_core::acceleration::tether::ExtensionDelivery;
type Acceptance = molten_fastpath_core::acceleration::accept::Acceptance;
type Message = super::super::super::FastPathMessage;
type Purpose = molten_fastpath_core::acceleration::helm::gauge::AttemptPurpose;

/// One accepted command between its acceptance and its base `Propose`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueuedProposal {
    pub position: usize,
    pub request_ref: String,
    pub operation: super::super::Operation,
    pub command: super::super::Command,
    /// The leader's own durable acknowledgement, when its classifier acknowledged the command.
    pub acknowledgement: Option<Box<Ack>>,
}

pub(in super::super) struct Attempt {
    pub(in super::super) collector: molten_fastpath_core::acceleration::muster::AttemptCollector,
    pub(in super::super) acknowledged: usize,
    pub(in super::super) purpose: Purpose,
}

pub(in super::super) struct Waiter {
    pub(in super::super) bound: Canonical,
    pub(in super::super) original: Submission,
    /// Past the tracking bound: proposed to the base engine alone and delivered on its commit.
    pub(in super::super) is_original_only: bool,
}

/// The leader's state for one term.
pub(in super::super) struct Leadership {
    pub(in super::super) term: u64,
    pub(in super::super) reports:
        std::collections::BTreeMap<String, molten_fastpath_core::acceleration::recover::RecoveryReport>,
    pub(in super::super) report_requests: u32,
    pub(in super::super) recovery: Option<super::super::recover::Planned>,
    pub(in super::super) is_resumed: bool,
    next_position: usize,
    is_order_broken: bool,
    pub(in super::super) attempts: std::collections::BTreeMap<String, Attempt>,
    pub(in super::super) waiting: std::collections::BTreeMap<String, Waiter>,
    pub(in super::super) held: std::collections::VecDeque<(super::super::Operation, super::super::Command, u64)>,
}

impl Leadership {
    pub(in super::super) fn is_marker(&self, request_ref: &str) -> bool {
        self.recovery.as_ref().is_some_and(|planned| planned.marker.request_ref == request_ref)
    }

    pub(in super::super) fn is_order_broken(&self) -> bool {
        self.is_order_broken
    }
}

impl<D: super::super::AcceptanceDurability, B: super::super::ProposalBuffer, R: super::super::FastPathRouter>
    super::super::FastPathNode<D, B, R>
{
    /// Become the term's proposer: pause new-view work and ask every replica for its report.
    pub(in super::super) fn begin_leadership(&mut self) {
        let is_view_change = self.gate.state().base_view < self.term;
        if is_view_change && let Err(issue) = self.gate.begin_view_change(self.term) {
            self.set_fault(super::super::NodeFault::Recovery(issue));
        }
        let mut reports = std::collections::BTreeMap::new();
        if let Some(report) = self.report.clone().filter(|report| report.base_view == self.term) {
            reports.insert(self.config.node_id.clone(), report);
        }
        self.lead = Some(Leadership {
            term: self.term,
            reports,
            report_requests: 0,
            recovery: None,
            is_resumed: false,
            next_position: 1,
            is_order_broken: false,
            attempts: std::collections::BTreeMap::new(),
            waiting: std::collections::BTreeMap::new(),
            held: std::collections::VecDeque::new(),
        });
        self.request_reports();
    }

    /// Leadership ended: every unresolved submission is uncertain, since the base engine may still
    /// commit it under the next leader.
    pub(in super::super) fn close_leadership(&mut self) {
        let Some(lead) = self.lead.take() else {
            return;
        };
        let waiting = lead.waiting.into_values().map(|waiter| waiter.bound.identity);
        let held = lead.held.into_iter().map(|(operation, _, _)| operation);
        let unresolved: Vec<super::super::Operation> = waiting
            .chain(held)
            .filter(|operation| self.delivered.applied_session_operation(operation).is_none())
            .collect();
        for operation in unresolved {
            self.refuse(operation, Outcome::Uncertain);
        }
    }

    pub(in super::super) fn refuse(&mut self, operation: super::super::Operation, outcome: Outcome) {
        self.effects.push(super::super::NodeEffect::Deliver(Delivery { operation, outcome }));
    }

    /// Admit one client submission. Before the recovery marker commits, work is held, never
    /// proposed; afterwards it takes the next durable acceptance position and enters the buffer.
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub fn submit(&mut self, operation: super::super::Operation, command: super::super::Command, fencing_epoch: u64) {
        let Some(lead) = self.lead.as_ref() else {
            return self.refuse(operation, Outcome::Retryable);
        };
        let is_held = !lead.is_resumed || !self.gate.admits_new_view_work();
        let is_full = lead.held.len() >= super::super::MAX_HELD_SUBMISSIONS;
        if fencing_epoch != self.fencing_epoch {
            return self.refuse(operation, Outcome::Denied);
        }
        if is_held && is_full {
            return self.refuse(operation, Outcome::Retryable);
        }
        if is_held {
            if let Some(lead) = self.lead.as_mut() {
                lead.held.push_back((operation, command, fencing_epoch));
            }
            self.counters.held = self.counters.held.saturating_add(1);
            return;
        }
        self.admit(operation, command);
    }

    pub(in super::super) fn drain_held(&mut self) {
        let held = self.lead.as_mut().map(|lead| std::mem::take(&mut lead.held)).unwrap_or_default();
        for (operation, command, fencing_epoch) in held {
            self.submit(operation, command, fencing_epoch);
        }
    }

    fn admit(&mut self, operation: super::super::Operation, command: super::super::Command) {
        let Ok(request_ref) = super::super::super::request_ref(&operation) else {
            return self.refuse(operation, Outcome::Denied);
        };
        if let Some(applied) = self.delivered.applied_session_operation(&operation) {
            let outcome = if *applied == operation {
                Outcome::Committed
            } else {
                Outcome::Denied
            };
            self.counters.duplicates_suppressed = self.counters.duplicates_suppressed.saturating_add(1);
            return self.refuse(operation, outcome);
        }
        let is_waiting = self.lead.as_ref().is_some_and(|lead| lead.waiting.contains_key(&request_ref));
        if is_waiting {
            return self.refuse(operation, Outcome::Retryable);
        }
        if !self.track(request_ref.clone(), operation.clone(), command.clone()) {
            return self.bypass(request_ref, operation, &command);
        }
        let (position, acknowledgement) = match self.accept_durably(&operation, &command) {
            Some(Acceptance::Acknowledged(acknowledgement)) => (acknowledgement.position, Some(acknowledgement)),
            Some(Acceptance::Withheld { position, .. }) => (position, None),
            None => return self.refuse(operation, Outcome::Retryable),
        };
        self.wait_for(&request_ref, &operation, false);
        self.buffer.push(QueuedProposal {
            position,
            request_ref,
            operation,
            command,
            acknowledgement,
        });
        self.release();
    }

    pub(in super::super) fn submission(&self, path: PathKind, operation: &super::super::Operation) -> Submission {
        Submission {
            path,
            operation: Canonical {
                identity: operation.clone(),
                fencing_epoch: self.fencing_epoch,
            },
            proposer_id: self.config.node_id.clone(),
            acceleration_view: self.log.scope().acceleration_view,
            base_view: self.term,
        }
    }

    pub(in super::super) fn wait_for(
        &mut self,
        request_ref: &str,
        operation: &super::super::Operation,
        is_original_only: bool,
    ) {
        let original = self.submission(PathKind::Original, operation);
        if let Some(lead) = self.lead.as_mut() {
            lead.waiting.insert(request_ref.to_owned(), Waiter {
                bound: original.operation.clone(),
                original,
                is_original_only,
            });
        }
    }

    /// Release buffered proposals to the base engine and fan each one out, checking each release
    /// against the next acceptance position.
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub(in super::super) fn release(&mut self) {
        for queued in self.buffer.release() {
            let Some(lead) = self.lead.as_mut() else {
                return;
            };
            if queued.position != lead.next_position {
                lead.is_order_broken = true;
                self.counters.order_violations = self.counters.order_violations.saturating_add(1);
            }
            lead.next_position = queued.position.saturating_add(1);
            self.effects.push(super::super::NodeEffect::Propose(super::super::super::BaseProposal {
                request_ref: queued.request_ref.clone(),
                command_ref: queued.operation.command_ref.clone(),
                command_schema_ref: queued.command.command_schema_ref.clone(),
            }));
            for peer in self.peers() {
                let frame = self.frame(&peer, Message::Accept {
                    operation: Box::new(queued.operation.clone()),
                    command: queued.command.clone(),
                });
                self.send(frame);
            }
            self.start_attempt(queued);
        }
    }
}
