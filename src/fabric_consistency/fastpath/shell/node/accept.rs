//! The replica side of the node: durable acceptance before acknowledgement, frame admission by
//! term and epoch, pausing on a new term, and installing a resumed view.

type Acceptance = molten_fastpath_core::acceleration::accept::Acceptance;
type Persisted = molten_fastpath_core::acceleration::accept::PersistedAcceptance;
type Phase = molten_fastpath_core::succession::RecoveryPhase;
type Message = super::super::FastPathMessage;

/// The acceptance scope of `view` for this replica.
pub(super) fn scope(
    config: &super::FastPathConfig,
    view: u64,
) -> molten_fastpath_core::acceleration::accept::AcceptanceScope {
    molten_fastpath_core::acceleration::accept::AcceptanceScope {
        replica_id: config.node_id.clone(),
        acceleration_view: view,
        base_view: view,
        contract: config.contract.clone(),
        inflight_bound: config.resources.max_inflight_fast_attempts,
    }
}

impl<D: super::AcceptanceDurability, B: super::ProposalBuffer, R: super::FastPathRouter>
    super::FastPathReplica<D, B, R>
{
    /// Stage, persist, and only then accept `operation`. Nothing is acknowledged when the record is
    /// not durable: the durability port's ref is the only way into the acceptance log.
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub(super) fn accept_durably(
        &mut self,
        operation: &super::Operation,
        command: &super::Command,
    ) -> Option<Acceptance> {
        let record = self.log.stage(operation, command).ok()?;
        let durability_ref = match self.durability.persist(&record) {
            Ok(durability_ref) => durability_ref,
            Err(error) => {
                self.counters.persist_failures = self.counters.persist_failures.saturating_add(1);
                tracing::warn!(target: "molten_fastpath", %error, "fast acceptance not durable; withheld");
                return None;
            }
        };
        let accepted = self.log.accept(&Persisted { record, durability_ref });
        debug_assert!(!operation.command_ref.is_empty());
        debug_assert!(!command.command_ref.is_empty());
        match accepted {
            Ok(acceptance) => {
                self.counters.accepted = self.counters.accepted.saturating_add(1);
                Some(acceptance)
            }
            Err(issue) => {
                self.set_fault(super::FastPathFault::Acceptance(issue));
                None
            }
        }
    }

    /// Follow the base term, leadership, and epochs. A new term pauses the acceptance log and
    /// reports its order to the term's leader; a fencing change stops fast attempts.
    pub(super) fn observe_view(&mut self, base: &super::super::OriginView) -> crate::failures::Result<()> {
        if base.fencing_epoch != self.fencing_epoch {
            self.set_fault(super::FastPathFault::FencingChanged);
            self.fencing_epoch = base.fencing_epoch;
        }
        self.config_epoch = base.config_epoch;
        self.leader_id.clone_from(&base.leader_id);
        if base.term > self.term {
            super::leader::tally::close_view(self);
            self.term = base.term;
            self.reachable = std::iter::once(self.config.node_id.clone()).collect();
            self.pause_for(base.term);
        }
        let is_leading = self.lead.as_ref().is_some_and(|lead| lead.term == base.term);
        if base.is_leader && !is_leading {
            super::leader::lead::begin_term(self);
        }
        if !base.is_leader && self.lead.is_some() {
            super::leader::lead::close_term(self);
        }
        debug_assert_eq!(self.fencing_epoch, base.fencing_epoch);
        debug_assert_eq!(self.config_epoch, base.config_epoch);
        Ok(())
    }

    fn pause_for(&mut self, term: u64) {
        if self.log.scope().base_view >= term {
            return;
        }
        match self.log.pause(term) {
            Ok(report) => self.report = Some(report),
            Err(issue) => self.set_fault(super::FastPathFault::Acceptance(issue)),
        }
    }

    /// Admit one fast-path frame: only an admitted voter, to this replica, of this group, in this
    /// term under the current fencing and configuration epochs. Anything else is dropped and
    /// counted before it can touch acceptance or an attempt.
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub fn on_frame(&mut self, frame: super::super::FastPathFrame) -> crate::failures::Result<()> {
        self.counters.frames_received = self.counters.frames_received.saturating_add(1);
        if !self.is_current(&frame) {
            self.counters.frames_rejected = self.counters.frames_rejected.saturating_add(1);
            return Ok(());
        }
        self.reachable.insert(frame.from.clone());
        match frame.message {
            Message::Accept { operation, command } => self.on_accept(&frame.from, *operation, command),
            Message::Acknowledge(acknowledgement) => super::leader::settle::on_acknowledgement(self, *acknowledgement),
            Message::RequestReports => self.on_request_reports(&frame.from),
            Message::Report { report, commands } => {
                super::leader::recover::on_report(self, &frame.from, report, commands)
            }
            Message::Install { view } => self.on_install(&frame.from, view),
        }
        Ok(())
    }

    fn is_current(&self, frame: &super::super::FastPathFrame) -> bool {
        let is_addressed = frame.to == self.config.node_id && frame.from != self.config.node_id;
        let is_member =
            self.config.voters.contains(&frame.from) && frame.group_binding_ref == self.config.group_binding_ref;
        let is_epoch = frame.term == self.term
            && frame.fencing_epoch == self.fencing_epoch
            && frame.config_epoch == self.config_epoch;
        is_addressed && is_member && is_epoch
    }

    fn is_from_leader(&self, from: &str) -> bool {
        self.lead.is_none() && self.leader_id.as_deref() == Some(from)
    }

    /// A follower accepts the leader's fan-out in arrival order and acknowledges it only once the
    /// acceptance is durable.
    fn on_accept(&mut self, from: &str, operation: super::Operation, command: super::Command) {
        let scope = self.log.scope();
        let is_normal_view = scope.acceleration_view == self.term && scope.base_view == self.term;
        if !self.is_from_leader(from) || !is_normal_view {
            self.counters.frames_rejected = self.counters.frames_rejected.saturating_add(1);
            return;
        }
        let Ok(request_ref) = super::super::request_ref(&operation) else {
            return;
        };
        if !self.track(request_ref, operation.clone(), command.clone()) {
            return;
        }
        debug_assert!(self.is_from_leader(from));
        debug_assert_eq!(self.log.scope().base_view, self.term);
        match self.accept_durably(&operation, &command) {
            Some(Acceptance::Acknowledged(acknowledgement)) => {
                self.counters.acknowledged = self.counters.acknowledged.saturating_add(1);
                let frame = self.frame(from, Message::Acknowledge(acknowledgement));
                self.send(frame);
            }
            Some(Acceptance::Withheld { .. }) => self.counters.withheld = self.counters.withheld.saturating_add(1),
            None => {}
        }
    }

    /// Answer the term's leader with this replica's report and the command of each position.
    fn on_request_reports(&mut self, from: &str) {
        let Some(report) = self.report.clone().filter(|report| report.base_view == self.term) else {
            return;
        };
        let commands: Option<Vec<super::Command>> = report
            .accepted
            .iter()
            .map(|operation| {
                let request_ref = super::super::request_ref(operation).ok()?;
                self.known.get(&request_ref).map(|(_, command)| command.clone())
            })
            .collect();
        if let (true, Some(commands)) = (self.is_from_leader(from), commands) {
            let frame = self.frame(from, Message::Report { report, commands });
            self.send(frame);
        }
    }

    fn on_install(&mut self, from: &str, view: u64) {
        if self.is_from_leader(from) && view == self.term {
            self.install_view(view);
        }
    }

    /// Resume `view` locally: the acceptance log and the durable table start the view empty.
    pub(super) fn install_view(&mut self, view: u64) {
        let scope = self.log.scope();
        if scope.base_view != view || scope.acceleration_view >= view {
            return;
        }
        if let Err(issue) = self.log.install(view, Vec::new()) {
            self.set_fault(super::FastPathFault::Acceptance(issue));
            return;
        }
        if let Err(error) = self.durability.install(view) {
            tracing::warn!(target: "molten_fastpath", %error, "fast-acceptance table install failed");
            self.counters.persist_failures = self.counters.persist_failures.saturating_add(1);
        }
        self.known.clear();
        self.report = None;
    }

    /// A committed recovery marker anchors the base log. The marker of this node's own recovery
    /// resumes its view; another leader's marker resets this node's gate to that resumed view and
    /// installs it here.
    pub(super) fn observe_marker(&mut self, entry: &super::Entry) -> crate::failures::Result<()> {
        self.anchored.clear();
        if self.lead.as_ref().is_some_and(|lead| lead.is_marker(&entry.request_ref)) {
            return super::leader::recover::resume(self, entry);
        }
        let state = self.gate.state().clone();
        match state.phase {
            Phase::Normal if entry.term > state.acceleration_view => self.gate = super::Gate::new(entry.term),
            Phase::Paused if entry.term > state.last_normal_view && entry.term < state.base_view => {
                self.gate = super::Gate::new(entry.term);
                if let Err(issue) = self.gate.begin_view_change(state.base_view) {
                    self.set_fault(super::FastPathFault::Recovery(issue));
                }
            }
            Phase::Normal | Phase::Paused | Phase::Agreed | Phase::MarkerCommitted => {}
        }
        if self.lead.is_none() {
            self.install_view(entry.term);
        }
        debug_assert!(self.anchored.is_empty());
        debug_assert!(!entry.request_ref.is_empty());
        Ok(())
    }
}
