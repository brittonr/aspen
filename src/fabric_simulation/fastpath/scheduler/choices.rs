//! The scheduler's eligible choices: deliveries in any order, timers, client submissions, storage
//! completions, and every fault the remaining budget still allows.
//!
//! Faults and election timeouts are eligible only on every `fault_stride`-th choice, so seeded runs
//! interleave stable stretches with failures instead of spending the budget at once.

/// What a selected choice does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(in super::super) enum Action {
    Deliver(u64),
    Drop(u64),
    Duplicate(u64),
    ElectionTimeout(usize),
    /// Time passes at a follower while its leader's messages are delayed or lost: the minimum
    /// election timeout elapses without leader contact, before the follower's own timer fires.
    LapseLeaderContact(usize),
    /// The leader's messages are delayed past one election timeout: its heartbeat timer fires until
    /// it is cut off from a quorum (what it sends stays in flight), every follower's leader contact
    /// lapses, this replica's election timer fires, and its pre-vote round's frames arrive before
    /// anything else. Eligible and spending exactly as an election timeout.
    Depose(usize),
    Heartbeat(usize),
    Submit(usize),
    Persist(usize),
    Acknowledge(usize),
    Flush(usize),
    Crash(usize),
    Restart(usize),
    Isolate(usize),
    Heal,
    ExhaustStorage(usize),
    Cancel(usize),
    Drain(usize),
}

/// One eligible choice and the action it selects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct Candidate {
    pub choice: molten_core::fabric_simulation::EligibleChoice,
    pub action: Action,
}

/// Whether a replica option is eligible, its choice kind, its verb, and its action.
type ReplicaOption = (bool, molten_core::fabric_simulation::SchedulerChoiceKind, &'static str, Action);

impl super::super::model::cluster::FastPathWorld {
    /// Every choice eligible at `position`, sorted, one per choice id. Between fault steps, a world
    /// with nothing else to do waits for its next fault or timer instead of ending.
    pub(in super::super) fn candidates(&self, position: u64) -> Vec<Candidate> {
        let stride = u64::from(self.input.fault_stride);
        let is_fault_step = position.checked_rem(stride).is_none_or(|remainder| remainder == 0);
        let candidates = self.gated_candidates(is_fault_step);
        if candidates.is_empty() && !is_fault_step {
            return self.gated_candidates(true);
        }
        candidates
    }

    fn gated_candidates(&self, is_fault_step: bool) -> Vec<Candidate> {
        let mut candidates = self.frame_candidates(is_fault_step);
        candidates.extend(self.replica_candidates(is_fault_step));
        candidates.extend(self.client_candidates(is_fault_step));
        candidates.sort_by(|left, right| left.choice.cmp(&right.choice));
        let mut seen = std::collections::BTreeSet::new();
        candidates.retain(|candidate| seen.insert(candidate.choice.choice_id.clone()));
        candidates
    }

    fn candidate(
        &self,
        kind: molten_core::fabric_simulation::SchedulerChoiceKind,
        choice_id: String,
        node: Option<usize>,
        action: Action,
    ) -> Candidate {
        let (node_id, generation) = node.map_or_else(
            || ("world".to_owned(), 0),
            |index| (self.nodes[index].id.clone(), self.nodes[index].incarnation),
        );
        Candidate {
            choice: molten_core::fabric_simulation::EligibleChoice {
                kind,
                choice_id,
                node_id,
                generation,
                ready_at_tick: 0,
            },
            action,
        }
    }

    fn frame_candidates(&self, is_fault_step: bool) -> Vec<Candidate> {
        // Each frame offers at most a delivery, a drop and a duplicate.
        let mut candidates = Vec::with_capacity(self.frames.len().saturating_mul(3));
        let kind = molten_core::fabric_simulation::SchedulerChoiceKind::FaultActivation;
        for (id, frame) in self.frames.iter().filter(|(_, frame)| !self.is_partitioned(frame)) {
            let route = frame.route(&frame.descriptor(|command_ref| self.operation_index(command_ref)));
            let to = Some(frame.to);
            let deliver = Action::Deliver(*id);
            candidates.push(self.candidate(
                molten_core::fabric_simulation::SchedulerChoiceKind::MessageDelivery,
                format!("deliver:{route}"),
                to,
                deliver,
            ));
            if is_fault_step && self.budget.drops > 0 {
                candidates.push(self.candidate(kind, format!("drop:{route}"), to, Action::Drop(*id)));
            }
            if is_fault_step && self.budget.duplicates > 0 {
                candidates.push(self.candidate(kind, format!("duplicate:{route}"), to, Action::Duplicate(*id)));
            }
        }
        candidates
    }

    fn replica_candidates(&self, is_fault_step: bool) -> Vec<Candidate> {
        // Each replica offers at most its twelve options, and the world one heal.
        let mut candidates = Vec::with_capacity(self.nodes.len().saturating_mul(12).saturating_add(1));
        for (index, node) in self.nodes.iter().enumerate() {
            let eligible = self.replica_options(index, node, is_fault_step).into_iter().filter(|option| option.0);
            for (_, kind, verb, action) in eligible {
                candidates.push(self.candidate(kind, format!("{verb}:{}", node.id), Some(index), action));
            }
        }
        if is_fault_step && self.isolated.is_some() {
            candidates.push(self.candidate(
                molten_core::fabric_simulation::SchedulerChoiceKind::FaultActivation,
                "heal".to_owned(),
                None,
                Action::Heal,
            ));
        }
        candidates
    }

    /// A leaderless group with no frame in flight always has an election timer to fire on a fault
    /// step; otherwise a timeout spends the budget like any fault. A deposition is a timeout whose
    /// leader's messages were delayed past one election timeout, so a live leader's group grants
    /// the pre-vote a plain timeout's stickiness refuses. A follower's leader contact also
    /// lapses alone whenever its timer could fire, and spends nothing: it fires no timer
    /// itself.
    fn replica_options(
        &self,
        index: usize,
        node: &super::super::model::host::Node,
        is_fault_step: bool,
    ) -> [ReplicaOption; 12] {
        let is_active = node.is_up && !node.is_draining;
        let is_leader = node.raft.role == molten_raft_core::model::ReplicaRole::Leader;
        let is_faultable = is_active && is_fault_step;
        let budget = &self.budget;
        let is_timer_free = budget.election_timeouts > 0 || self.is_idle_and_leaderless();
        [
            (
                is_faultable && !is_leader && is_timer_free,
                molten_core::fabric_simulation::SchedulerChoiceKind::TimerFire,
                "timeout",
                Action::ElectionTimeout(index),
            ),
            (
                is_faultable && !is_leader && is_timer_free,
                molten_core::fabric_simulation::SchedulerChoiceKind::TimerFire,
                "depose",
                Action::Depose(index),
            ),
            (
                is_faultable && node.raft.is_leader_contact_fresh && is_timer_free,
                molten_core::fabric_simulation::SchedulerChoiceKind::TimerFire,
                "lapse",
                Action::LapseLeaderContact(index),
            ),
            (
                is_active && is_leader && budget.heartbeats > 0,
                molten_core::fabric_simulation::SchedulerChoiceKind::TimerFire,
                "heartbeat",
                Action::Heartbeat(index),
            ),
            (
                is_active && node.staged.is_some(),
                molten_core::fabric_simulation::SchedulerChoiceKind::StorageCompletion,
                "persist",
                Action::Persist(index),
            ),
            (
                is_active && node.persisted.is_some(),
                molten_core::fabric_simulation::SchedulerChoiceKind::StorageCompletion,
                "ack",
                Action::Acknowledge(index),
            ),
            (
                is_active && !node.unflushed.is_empty(),
                molten_core::fabric_simulation::SchedulerChoiceKind::StorageCompletion,
                "flush",
                Action::Flush(index),
            ),
            (
                is_faultable && budget.crashes > 0,
                molten_core::fabric_simulation::SchedulerChoiceKind::ProcessLifecycle,
                "crash",
                Action::Crash(index),
            ),
            (
                !node.is_up,
                molten_core::fabric_simulation::SchedulerChoiceKind::ProcessLifecycle,
                "restart",
                Action::Restart(index),
            ),
            (
                is_faultable && budget.drains > 0,
                molten_core::fabric_simulation::SchedulerChoiceKind::ProcessLifecycle,
                "drain",
                Action::Drain(index),
            ),
            (
                is_fault_step && self.isolated.is_none() && budget.partitions > 0,
                molten_core::fabric_simulation::SchedulerChoiceKind::FaultActivation,
                "isolate",
                Action::Isolate(index),
            ),
            (
                is_faultable && node.staged.is_some() && budget.storage_exhaustions > 0,
                molten_core::fabric_simulation::SchedulerChoiceKind::FaultActivation,
                "exhaust",
                Action::ExhaustStorage(index),
            ),
        ]
    }

    fn client_candidates(&self, is_fault_step: bool) -> Vec<Candidate> {
        // Each operation offers at most a submission and a cancellation.
        let mut candidates = Vec::with_capacity(self.workload.len().saturating_mul(2));
        for operation in 0..self.workload.len() {
            let name = super::super::model::names::operation_id(operation);
            if self.is_submittable(operation, is_fault_step) {
                let submit = Action::Submit(operation);
                candidates.push(self.candidate(
                    molten_core::fabric_simulation::SchedulerChoiceKind::Runnable,
                    format!("submit:{name}"),
                    None,
                    submit,
                ));
            }
            let is_cancellable =
                is_fault_step && self.budget.cancellations > 0 && self.has_request_in_flight(operation);
            if is_cancellable {
                let cancel = Action::Cancel(operation);
                candidates.push(self.candidate(
                    molten_core::fabric_simulation::SchedulerChoiceKind::Runnable,
                    format!("cancel:{name}"),
                    None,
                    cancel,
                ));
            }
        }
        candidates
    }

    /// An open-loop client submits any operation at any time. A closed-loop client submits in order
    /// and waits for the previous operation to commit or be cancelled, except on a fault step,
    /// where it gives up waiting.
    fn is_submittable(&self, operation: usize, is_fault_step: bool) -> bool {
        if self.submitted.contains(&operation) {
            return false;
        }
        if !self.input.is_closed_loop_client {
            return true;
        }
        let Some(previous) = operation.checked_sub(1) else {
            return true;
        };
        let is_previous_settled = self.cancelled.contains(&previous)
            || self.nodes.iter().any(|node| self.catalog.command_projection(&node.raft).contains(&previous));
        self.submitted.contains(&previous) && (is_previous_settled || is_fault_step)
    }

    pub(in super::super) fn has_request_in_flight(&self, operation: usize) -> bool {
        self.frames
            .values()
            .any(|frame| frame.payload == super::super::model::wire::Payload::Request(operation))
    }
}
