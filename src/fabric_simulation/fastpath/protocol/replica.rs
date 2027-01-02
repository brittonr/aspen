//! Replica-side fast path: stage, persist, then accept and acknowledge each request in order;
//! pause and report on a view change; install the recovered order when the view resumes.
//!
//! The pipeline holds one request at a time, so command positions are taken in arrival order.
//! Persist-before-acknowledge is the shell contract [`AcceptanceLog::accept`] demands: only a
//! durable record is accepted, and the acknowledgement leaves in the same step.

impl super::super::model::cluster::FastPathWorld {
    /// A client request for workload operation `operation` reached `node`.
    pub(in super::super) fn receive_request(
        &mut self,
        node: usize,
        operation: super::super::model::cluster::OperationIndex,
    ) {
        if self.nodes[node].is_draining {
            self.count("request-refused-draining");
            return;
        }
        if !self.nodes[node].inbox.contains(&operation.0) {
            self.nodes[node].inbox.push(operation.0);
        }
        self.advance_pipeline(node);
    }

    /// Stage queued requests while the pipeline is free. Before the first installed view there is
    /// no proposer to acknowledge to, and a paused log keeps requests queued for the next view.
    pub(in super::super) fn advance_pipeline(&mut self, node: usize) {
        while self.nodes[node].staged.is_none() && self.nodes[node].persisted.is_none() {
            let Some(&operation) = self.nodes[node].inbox.first() else {
                return;
            };
            if self.nodes[node].log.scope().acceleration_view == 0 {
                return;
            }
            let workload = &self.workload[operation];
            match self.nodes[node].log.stage(&workload.identity, &workload.command) {
                Err(molten_fastpath_core::acceleration::accept::AcceptanceIssue::Paused) => return,
                Err(issue) => {
                    self.nodes[node].inbox.remove(0);
                    self.count(&format!("stage-refused:{issue}"));
                }
                Ok(record) => {
                    self.nodes[node].inbox.remove(0);
                    if self.has_defect(super::super::model::config::FastPathDefect::AcknowledgeBeforePersist) {
                        let claimed = claimed_before_write(record);
                        self.accept(node, &claimed);
                        self.nodes[node].unflushed.push(claimed);
                    } else {
                        self.nodes[node].staged = Some(record);
                    }
                }
            }
        }
    }

    /// The record the log stages for `record`'s command now, if it still takes the same position in
    /// the same view; its decision may have changed as earlier commands committed.
    fn current_record(
        &self,
        node: usize,
        record: &molten_fastpath_core::acceleration::accept::AcceptanceRecord,
    ) -> Option<molten_fastpath_core::acceleration::accept::AcceptanceRecord> {
        let fresh = self.nodes[node].log.stage(&record.operation, &record.command).ok()?;
        (fresh.position == record.position && fresh.base_view == record.base_view).then_some(fresh)
    }

    /// The durability port completes the write of the record staged now; a command that no longer
    /// takes its position is discarded instead.
    pub(in super::super) fn persist(&mut self, node: usize) {
        let Some(staged) = self.nodes[node].staged.take() else {
            return;
        };
        let Some(record) = self.current_record(node, &staged) else {
            self.count("persist-discarded-stale");
            self.advance_pipeline(node);
            return;
        };
        let persisted = durable_acceptance(record);
        self.nodes[node].durable.records.push(persisted.clone());
        self.nodes[node].persisted = Some(persisted);
    }

    /// Accept the durable record and acknowledge it, then stage the next request. A record whose
    /// decision changed since its write is rewritten at its position first, so the acceptance is
    /// always of the record that is durable.
    pub(in super::super) fn acknowledge(&mut self, node: usize) {
        if let Some(persisted) = self.nodes[node].persisted.take() {
            match self.current_record(node, &persisted.record) {
                None => self.count("acknowledge-discarded-stale"),
                Some(record) if record == persisted.record => self.accept(node, &persisted),
                Some(record) => {
                    let rewritten = durable_acceptance(record);
                    let position = rewritten.record.position;
                    let durable = self.nodes[node].durable.records.iter_mut().rev();
                    if let Some(slot) = durable.take(1).find(|slot| slot.record.position == position) {
                        *slot = rewritten.clone();
                    }
                    self.count("acceptance-rewritten");
                    self.accept(node, &rewritten);
                }
            }
        }
        self.advance_pipeline(node);
    }

    /// Write the oldest acknowledged record that is not yet durable (`AcknowledgeBeforePersist`).
    pub(in super::super) fn flush(&mut self, node: usize) {
        if self.nodes[node].unflushed.is_empty() {
            return;
        }
        let record = self.nodes[node].unflushed.remove(0);
        if record.record.base_view == self.nodes[node].durable.view {
            self.nodes[node].durable.records.push(record);
        } else {
            self.count("flush-discarded-stale");
        }
    }

    fn accept(&mut self, node: usize, persisted: &molten_fastpath_core::acceleration::accept::PersistedAcceptance) {
        let Some(operation) = self.operation_index(&persisted.record.operation.command_ref) else {
            return;
        };
        match self.nodes[node].log.accept(persisted) {
            Ok(molten_fastpath_core::acceleration::accept::Acceptance::Acknowledged(acknowledgement)) => {
                self.propose_if_proposer(node, super::super::model::cluster::OperationIndex(operation));
                self.route_acknowledgement(node, *acknowledgement);
            }
            Ok(molten_fastpath_core::acceleration::accept::Acceptance::Withheld { cause, .. }) => {
                self.count(&format!("withheld:{cause:?}"));
                self.propose_if_proposer(node, super::super::model::cluster::OperationIndex(operation));
            }
            Err(issue) => self.count(&format!("accept-refused:{issue}")),
        }
    }

    /// Send an acknowledgement to the leader of its view, or observe it locally.
    fn route_acknowledgement(
        &mut self,
        node: usize,
        acknowledgement: molten_fastpath_core::acceleration::accept::PositionedAcknowledgement,
    ) {
        let view = acknowledgement.acknowledgement.acceleration_view;
        match self.nodes[node].view_leaders.get(&view).copied() {
            Some(leader) if leader == node => self.observe_acknowledgement(node, acknowledgement),
            Some(leader) => self.send(
                super::super::model::cluster::FrameRoute { from: node, to: leader },
                super::super::model::wire::Payload::Acknowledgement(Box::new(acknowledgement)),
            ),
            None => self.count("acknowledgement-unrouted"),
        }
    }

    /// Join the Raft term as the next base view: pause and report the acceptance order.
    pub(in super::super) fn join_view(&mut self, node: usize) -> crate::failures::Result<()> {
        let term = self.nodes[node].raft.current_term;
        let joined = self.nodes[node].straddled_view.unwrap_or(self.nodes[node].log.scope().base_view);
        if term <= joined {
            return Ok(());
        }
        let report = if self.has_defect(super::super::model::config::FastPathDefect::ViewStraddledAcknowledgement) {
            self.nodes[node].straddled_view = Some(term);
            molten_fastpath_core::acceleration::recover::RecoveryReport {
                replica_id: self.nodes[node].id.clone(),
                base_view: term,
                accepted: self.nodes[node].log.accepted(),
            }
        } else {
            let report = self.nodes[node].log.pause(term).map_err(acceptance_failure)?;
            self.nodes[node].durable.paused_view = Some(term);
            report
        };
        debug_assert!(term > joined);
        debug_assert_eq!(report.base_view, term);
        self.publish_report(node, report);
        Ok(())
    }

    /// Keep a report locally and send it to every other replica.
    pub(in super::super) fn publish_report(
        &mut self,
        node: usize,
        report: molten_fastpath_core::acceleration::recover::RecoveryReport,
    ) {
        self.broadcast(node, &super::super::model::wire::Payload::Report(Box::new(report.clone())));
        self.receive_report(node, report);
    }

    pub(in super::super) fn receive_report(
        &mut self,
        node: usize,
        report: molten_fastpath_core::acceleration::recover::RecoveryReport,
    ) {
        let replica = &mut self.nodes[node];
        if report.base_view < replica.reports_view {
            return;
        }
        if report.base_view > replica.reports_view {
            replica.reports.clear();
            replica.reports_view = report.base_view;
        }
        replica.reports.insert(report.replica_id.clone(), report);
        super::recovery::progress_catchup(self, node);
    }

    /// Install a resumed view's recovered order: reset the durable store and reopen the log.
    pub(in super::super) fn install_view(
        &mut self,
        node: usize,
        leader: super::super::model::cluster::LeaderIndex,
        view: u64,
        recovered: &[usize],
    ) {
        let scope = self.nodes[node].log.scope().clone();
        if scope.acceleration_view >= view || scope.base_view > view {
            self.count("install-ignored-stale");
            return;
        }
        let order: Vec<_> = recovered.iter().map(|index| self.workload[*index].identity.clone()).collect();
        let replica = &mut self.nodes[node];
        let paused = if scope.base_view < view {
            replica.log.pause(view).map(|_| ())
        } else {
            Ok(())
        };
        let installed = paused.and_then(|()| replica.log.install(view, order.clone()));
        if let Err(issue) = installed {
            self.count(&format!("install-refused:{issue}"));
            return;
        }
        let replica = &mut self.nodes[node];
        replica.durable = super::super::model::host::DurableAcceptance {
            view,
            installed: order,
            records: Vec::new(),
            paused_view: None,
        };
        replica.straddled_view = None;
        replica.staged = None;
        replica.persisted = None;
        replica.view_leaders.insert(view, leader.0);
        debug_assert_eq!(replica.durable.view, view);
        debug_assert_eq!(replica.durable.installed.len(), recovered.len());
        self.advance_pipeline(node);
    }
}

pub(in super::super) fn acceptance_failure(
    issue: molten_fastpath_core::acceleration::accept::AcceptanceIssue,
) -> crate::failures::Failure {
    crate::fabric_consistency::fastpath::failure(issue)
}

fn claimed_before_write(
    record: molten_fastpath_core::acceleration::accept::AcceptanceRecord,
) -> molten_fastpath_core::acceleration::accept::PersistedAcceptance {
    molten_fastpath_core::acceleration::accept::PersistedAcceptance {
        record,
        durability_ref: "claimed-before-write".to_owned(),
    }
}

/// `record` as the durability port reports it written.
fn durable_acceptance(
    record: molten_fastpath_core::acceleration::accept::AcceptanceRecord,
) -> molten_fastpath_core::acceleration::accept::PersistedAcceptance {
    let durability_ref = crate::fabric_simulation::blake3_ref(
        format!("fastpath-sim-acceptance\n{}\n{}\n{}", record.replica_id, record.base_view, record.position).as_bytes(),
    );
    molten_fastpath_core::acceleration::accept::PersistedAcceptance { record, durability_ref }
}
