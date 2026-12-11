//! Leader-side recovery: collect a recovery quorum's reports, plan the ordered recovery against the
//! durable base log, propose the recovered commands in order and then the marker, and hold all
//! client work until the marker commits. Recovered commands the base engine already committed are
//! deduplicated by session operation through the committed-command `ApplicationLedger`, never
//! proposed twice.

type Report = molten_fastpath_core::acceleration::recover::RecoveryReport;
type Plan = molten_fastpath_core::acceleration::recover::RecoveryPlan;
type Message = super::super::super::FastPathMessage;

/// The most times a leader re-asks for missing recovery reports in one term.
pub const MAX_REPORT_REQUESTS: u32 = 8;

/// An agreed recovery: the plan, its marker proposal, and the view it recovers from.
pub(in super::super) struct Planned {
    pub(in super::super) plan: Plan,
    pub(in super::super) marker: super::super::super::BaseProposal,
    pub(in super::super) last_normal_view: u64,
}

impl<D: super::super::AcceptanceDurability, B: super::super::ProposalBuffer, R: super::super::FastPathRouter>
    super::super::FastPathNode<D, B, R>
{
    pub(in super::super) fn request_reports(&mut self) {
        let peers = self.peers();
        let Some(lead) = self.lead.as_mut() else {
            return;
        };
        if lead.recovery.is_some() || lead.report_requests >= MAX_REPORT_REQUESTS {
            return;
        }
        lead.report_requests = lead.report_requests.saturating_add(1);
        let missing: Vec<String> = peers.into_iter().filter(|peer| !lead.reports.contains_key(peer)).collect();
        for peer in missing {
            let frame = self.frame(&peer, Message::RequestReports);
            self.send(frame);
        }
    }

    /// Keep one report per admitted replica of this term, and learn the commands it names: a
    /// recovered command is proposed with the command its reporters accepted.
    pub(in super::super) fn on_report(&mut self, from: &str, report: Report, commands: Vec<super::super::Command>) {
        let is_wanted = self.lead.as_ref().is_some_and(|lead| lead.recovery.is_none());
        let is_aligned = commands.len() == report.accepted.len();
        if !is_wanted || !is_aligned || report.replica_id != from || report.base_view != self.term {
            self.counters.frames_rejected = self.counters.frames_rejected.saturating_add(1);
            return;
        }
        for (operation, command) in report.accepted.iter().zip(commands) {
            if let Ok(request_ref) = super::super::super::request_ref(operation) {
                self.track(request_ref, operation.clone(), command);
            }
        }
        if let Some(lead) = self.lead.as_mut() {
            lead.reports.insert(from.to_owned(), report);
        }
    }

    /// Plan once a quorum reported and the leader's own term entry committed every earlier entry;
    /// after the view resumes, release held work.
    pub(in super::super) fn advance_leader(
        &mut self,
        base: &super::super::super::BaseView,
    ) -> crate::failures::Result<()> {
        let Some(lead) = self.lead.as_ref() else {
            return Ok(());
        };
        if lead.is_resumed {
            self.drain_held();
            return Ok(());
        }
        let is_ready = lead.recovery.is_none() && base.is_term_committed;
        if is_ready && lead.reports.len() >= self.config.quorums.majority {
            return self.plan_recovery();
        }
        if is_ready {
            self.request_reports();
        }
        Ok(())
    }

    /// The anchored base log as operations: reported or known identities, and for any command no
    /// report names an identity that cannot match a report, which only shortens the recovery.
    fn base_log(&self, reports: &[Report]) -> Vec<super::super::Operation> {
        let reported = reports.iter().flat_map(|report| report.accepted.iter());
        let mut identities: std::collections::BTreeMap<String, super::super::Operation> = self
            .known
            .iter()
            .map(|(request_ref, (operation, _))| (request_ref.clone(), operation.clone()))
            .collect();
        for operation in reported {
            if let Ok(request_ref) = super::super::super::request_ref(operation) {
                identities.entry(request_ref).or_insert_with(|| operation.clone());
            }
        }
        self.anchored
            .iter()
            .map(|entry| {
                identities.get(&entry.request_ref).cloned().unwrap_or_else(|| super::super::Operation {
                    command_ref: entry.command_ref.clone(),
                    session_ref: entry.request_ref.clone(),
                    session_sequence: entry.index,
                    group_ref: String::new(),
                    extension_generation: 0,
                    application_schema_ref: String::new(),
                    policy_ref: String::new(),
                    authority_ref: String::new(),
                    resource_ref: String::new(),
                    engine_epoch: 0,
                })
            })
            .collect()
    }

    // r[impl molten.consensus.fast_path_acceleration.recovery]
    fn plan_recovery(&mut self) -> crate::failures::Result<()> {
        let reports: Vec<Report> =
            self.lead.as_ref().map(|lead| lead.reports.values().cloned().collect()).unwrap_or_default();
        let base_log = self.base_log(&reports);
        let quorums = molten_fastpath_core::acceleration::recover::RecoveryQuorums {
            replicas: self.config.voters.clone(),
            quorums: self.config.quorums,
        };
        let planned = molten_fastpath_core::acceleration::recover::plan_recovery(&reports, &base_log, &quorums);
        let plan = match planned {
            Ok(plan) => plan,
            Err(issue) => {
                self.set_fault(super::super::NodeFault::Recovery(issue));
                return Ok(());
            }
        };
        let evidence = molten_fastpath_core::acceleration::recover::RecoveryEvidence {
            reports: &reports,
            base_log: &base_log,
            quorums: &quorums,
        };
        if let Err(issue) = self.gate.agree(&plan, evidence) {
            self.set_fault(super::super::NodeFault::Recovery(issue));
            return Ok(());
        }
        if !u32::try_from(plan.ordered.len()).is_ok_and(|len| len <= self.config.resources.max_recovery_set) {
            self.set_fault(super::super::NodeFault::RecoverySetOverEnvelope);
        }
        let marker = super::super::super::marker_proposal(&plan.marker, self.term)?;
        let last_normal_view = self.gate.state().last_normal_view;
        self.propose_recovered(&plan);
        self.effects.push(super::super::NodeEffect::Propose(marker.clone()));
        if let Some(lead) = self.lead.as_mut() {
            lead.recovery = Some(Planned {
                plan,
                marker,
                last_normal_view,
            });
        }
        self.drain_recovered_duplicates();
        Ok(())
    }

    /// Propose every recovered command in order, with the command its reporters accepted, except
    /// one whose session operation the base engine already committed: that one is observed as
    /// committed instead of being applied twice.
    // r[impl molten.consensus.fast_path_acceleration.dual_path]
    fn propose_recovered(&mut self, plan: &Plan) {
        let proposals: Vec<super::super::NodeEffect> = plan
            .ordered
            .iter()
            .filter(|operation| self.committed.applied_session_operation(operation).is_none())
            .filter_map(|operation| self.recovered_proposal(operation))
            .map(super::super::NodeEffect::Propose)
            .collect();
        self.effects.extend(proposals);
    }

    /// The base proposal of a recovered operation, with the command its reporters accepted.
    fn recovered_proposal(&self, operation: &super::super::Operation) -> Option<super::super::super::BaseProposal> {
        let request_ref = super::super::super::request_ref(operation).ok()?;
        let (_, command) = self.known.get(&request_ref)?;
        Some(super::super::super::BaseProposal {
            command_ref: operation.command_ref.clone(),
            command_schema_ref: command.command_schema_ref.clone(),
            request_ref,
        })
    }

    /// Observe, in order, every next recovered command that is already committed by session.
    pub(in super::super) fn drain_recovered_duplicates(&mut self) {
        while let Some(next) = self.gate.next_recovery_append().cloned() {
            if self.committed.applied_session_operation(&next).is_none() {
                return;
            }
            if let Err(issue) = self.gate.observe_base_commit(&next) {
                return self.set_fault(super::super::NodeFault::Recovery(issue));
            }
            self.counters.recovered_duplicates = self.counters.recovered_duplicates.saturating_add(1);
        }
    }

    /// The leader's own marker committed at `entry`: seal the recovery, resume the view, install it
    /// here and on every replica, and record the recovery evidence.
    pub(in super::super) fn resume(&mut self, entry: &super::super::Entry) -> crate::failures::Result<()> {
        let Some(planned) = self.lead.as_mut().and_then(|lead| lead.recovery.take()) else {
            return Ok(());
        };
        self.drain_recovered_duplicates();
        let resumed = self.gate.commit_marker(&planned.plan.marker).and_then(|()| self.gate.resume(self.term));
        if let Err(issue) = resumed {
            self.set_fault(super::super::NodeFault::Recovery(issue));
            return Ok(());
        }
        self.install_view(self.term);
        for peer in self.peers() {
            let frame = self.frame(&peer, Message::Install { view: self.term });
            self.send(frame);
        }
        self.record_recovery(&planned, entry.index);
        if let Some(lead) = self.lead.as_mut() {
            lead.is_resumed = true;
        }
        Ok(())
    }
}
