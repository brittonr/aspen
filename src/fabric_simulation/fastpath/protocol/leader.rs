//! The leader's coordinator role: fast attempts over acknowledgements and ordered proposals.
//!
//! The acceleration view is the Raft term and the leader is its one active proposer. A leader
//! proposes every command it accepts, acknowledged or withheld, in its acceptance order, so the
//! command projection of the Raft log assigns each command the position its acceptance took.

#[derive(Debug, Clone, PartialEq, Eq)]
struct Attempt {
    collector: molten_fastpath_core::acceleration::muster::AttemptCollector,
    is_decided: bool,
}

/// One leader's coordination of one view; lost with leadership or a crash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct Coordinator {
    pub view: u64,
    pub gate: molten_fastpath_core::acceleration::recover::RecoveryGate,
    pub marker: Option<molten_fastpath_core::acceleration::recover::RecoveryMarker>,
    pub is_marker_proposed: bool,
    /// New-view work admitted at agreement: only under `ResumeBeforeMarker`.
    pub is_resumed_early: bool,
    attempts: std::collections::BTreeMap<usize, Attempt>,
    pub replies: molten_fastpath_core::quorate::ApplicationLedger,
}

/// What one acknowledgement did to its attempt.
#[octet::sealed_enum]
enum AcknowledgementOutcome {
    Refused(String),
    Pending,
    FastCommitted {
        position: usize,
        bound: Box<molten_fastpath_core::acceleration::tether::CanonicalOperation>,
        result: Box<molten_fastpath_core::acceleration::tether::PathResult>,
        gate_issue: Option<String>,
    },
}

impl Coordinator {
    /// Whether new-view work may be proposed and fast attempts decided.
    pub(in super::super) fn admits_new_view_work(&self) -> bool {
        self.gate.admits_new_view_work() || self.is_resumed_early
    }

    /// Record one acknowledgement of `operation` and decide its attempt once.
    fn observe(
        &mut self,
        operation: usize,
        scope: molten_fastpath_core::acceleration::muster::AttemptScope,
        acknowledgement: molten_fastpath_core::acceleration::accept::PositionedAcknowledgement,
        quorums: molten_fastpath_core::envelope::DerivedQuorums,
    ) -> AcknowledgementOutcome {
        let attempt = match self.attempts.entry(operation) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                match molten_fastpath_core::acceleration::muster::AttemptCollector::new(scope) {
                    Ok(collector) => entry.insert(Attempt {
                        collector,
                        is_decided: false,
                    }),
                    Err(issue) => return AcknowledgementOutcome::Refused(format!("attempt-refused:{issue}")),
                }
            }
        };
        if let Err(issue) = attempt.collector.observe_ack(acknowledgement) {
            return AcknowledgementOutcome::Refused(format!("attempt-refused:{issue}"));
        }
        let commit = (!attempt.is_decided).then(|| attempt.collector.fast_commit(quorums)).flatten();
        let Some(commit) = commit else {
            return AcknowledgementOutcome::Pending;
        };
        attempt.is_decided = true;
        let result =
            Box::new(attempt.collector.fast_result(&molten_fastpath_core::quorate::StableViewDecision::FastCommitted));
        let bound = Box::new(attempt.collector.bound().clone());
        let gate_issue = self.gate.record_fast_commit(&commit.operation).err().map(|issue| issue.to_string());
        debug_assert!(attempt.is_decided);
        debug_assert!(self.attempts.contains_key(&operation));
        AcknowledgementOutcome::FastCommitted {
            position: commit.position,
            bound,
            result,
            gate_issue,
        }
    }
}

impl super::super::model::cluster::FastPathWorld {
    /// Start or retire the coordinator as Raft leadership comes and goes.
    pub(in super::super) fn sync_leadership(&mut self, node: usize) {
        let raft = &self.nodes[node].raft;
        let (is_leader, term) = (raft.role == molten_raft_core::model::ReplicaRole::Leader, raft.current_term);
        let current = self.nodes[node].coordinator.as_ref().map(|coordinator| coordinator.view);
        if current.is_some() && (!is_leader || current != Some(term)) {
            self.retire_coordinator(node);
        }
        if !is_leader || current == Some(term) {
            return;
        }
        let mut gate = molten_fastpath_core::acceleration::recover::RecoveryGate::new(
            self.nodes[node].log.scope().acceleration_view,
        );
        if let Err(issue) = gate.begin_view_change(term) {
            self.count(&format!("gate-refused:{issue}"));
            return;
        }
        debug_assert!(is_leader);
        debug_assert!(self.nodes[node].coordinator.is_none());
        self.nodes[node].coordinator = Some(Coordinator {
            view: term,
            gate,
            marker: None,
            is_marker_proposed: false,
            is_resumed_early: false,
            attempts: std::collections::BTreeMap::new(),
            replies: molten_fastpath_core::quorate::ApplicationLedger::new(),
        });
    }

    /// Drop the coordinator, tallying how its undecided attempts stood.
    pub(in super::super) fn retire_coordinator(&mut self, node: usize) {
        if let Some(coordinator) = self.nodes[node].coordinator.take() {
            self.tally_attempts(&coordinator);
        }
    }

    /// Tally the undecided attempts of every coordinator still running when a run ends.
    pub(in super::super) fn tally_open_attempts(&mut self) {
        let coordinators: Vec<Coordinator> = self.nodes.iter().filter_map(|node| node.coordinator.clone()).collect();
        for coordinator in &coordinators {
            self.tally_attempts(coordinator);
        }
    }

    fn tally_attempts(&mut self, coordinator: &Coordinator) {
        for attempt in coordinator.attempts.values().filter(|attempt| !attempt.is_decided) {
            match attempt.collector.decide(self.quorums) {
                molten_fastpath_core::quorate::StableViewDecision::Fallback(reason) => {
                    self.count(&format!("fallback:{reason:?}"))
                }
                molten_fastpath_core::quorate::StableViewDecision::OriginalOnly
                | molten_fastpath_core::quorate::StableViewDecision::FastCommitted => self.count("attempt-open"),
            }
        }
    }

    /// Propose `operation` when `node` is the proposer of its normal view.
    pub(in super::super) fn propose_if_proposer(
        &mut self,
        node: usize,
        operation: super::super::model::cluster::OperationIndex,
    ) {
        let replica = &self.nodes[node];
        let is_proposer = replica.raft.role == molten_raft_core::model::ReplicaRole::Leader
            && replica.raft.current_term == replica.log.scope().acceleration_view
            && replica.coordinator.as_ref().is_some_and(Coordinator::admits_new_view_work);
        if !is_proposer {
            return;
        }
        self.propose(node, operation);
        let is_marker_due = self.nodes[node]
            .coordinator
            .as_ref()
            .is_some_and(|coordinator| coordinator.is_resumed_early && !coordinator.is_marker_proposed);
        if is_marker_due {
            self.propose_marker(node);
        }
    }

    /// Hand `operation` to Raft; the leader must append it at the next log index.
    pub(in super::super) fn propose(&mut self, node: usize, operation: super::super::model::cluster::OperationIndex) {
        let workload = &self.workload[operation.0];
        let event = molten_raft_core::model::ReplicaEvent::Propose {
            request_ref: workload.request_ref.clone(),
            command_ref: workload.command_content_ref.clone(),
            command_schema_ref: self.catalog.command_schema().to_owned(),
        };
        self.propose_entry(node, event);
    }

    pub(in super::super) fn propose_marker(&mut self, node: usize) {
        let Some(marker) = self.nodes[node].coordinator.as_mut().and_then(|coordinator| {
            coordinator.is_marker_proposed = true;
            coordinator.marker
        }) else {
            return;
        };
        let (request_ref, command_ref) = super::super::model::names::marker_refs(&marker);
        self.catalog.register_marker(command_ref.clone(), marker.base_view);
        self.evidence.sealed.insert(marker.base_view, marker.sealed_commands);
        let event = molten_raft_core::model::ReplicaEvent::Propose {
            request_ref,
            command_ref,
            command_schema_ref: self.catalog.marker_schema().to_owned(),
        };
        self.propose_entry(node, event);
    }

    fn propose_entry(&mut self, node: usize, event: molten_raft_core::model::ReplicaEvent) {
        let before = self.nodes[node].raft.log.len();
        super::stepping::raft_event(self, node, event);
        if self.nodes[node].raft.log.len() == before {
            self.count("proposal-not-appended");
        }
    }

    /// The coordinator observes one acknowledgement and decides the attempt it belongs to.
    pub(in super::super) fn observe_acknowledgement(
        &mut self,
        node: usize,
        acknowledgement: molten_fastpath_core::acceleration::accept::PositionedAcknowledgement,
    ) {
        let Some(operation) = self.operation_index(&acknowledgement.acknowledgement.operation.command_ref) else {
            return;
        };
        let Some(view) = self.nodes[node].coordinator.as_ref().filter(|c| c.admits_new_view_work()).map(|c| c.view)
        else {
            self.count("acknowledgement-without-coordinator");
            return;
        };
        let scope = super::convergence::attempt_scope(
            self,
            node,
            super::super::model::cluster::OperationIndex(operation),
            view,
        );
        let quorums = self.quorums;
        let Some(coordinator) = self.nodes[node].coordinator.as_mut() else {
            return;
        };
        debug_assert!(operation < self.workload.len());
        debug_assert_eq!(coordinator.view, view);
        match coordinator.observe(operation, scope, acknowledgement, quorums) {
            AcknowledgementOutcome::Pending => {}
            AcknowledgementOutcome::Refused(counter) => self.count(&counter),
            AcknowledgementOutcome::FastCommitted {
                position,
                bound,
                result,
                gate_issue,
            } => {
                self.evidence.fast_decisions.push(super::super::model::cluster::FastDecision {
                    view,
                    position,
                    operation,
                });
                if let Some(issue) = gate_issue {
                    self.count(&format!("gate-refused:{issue}"));
                }
                super::convergence::reply_for_committed(self, node, &bound, &result);
            }
        }
    }
}
