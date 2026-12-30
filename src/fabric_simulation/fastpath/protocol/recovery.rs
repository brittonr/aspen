//! A new leader's recovery: once its election no-op commits and a quorum has reported, plan the
//! ordered recovery over the committed base log, propose it and its marker through Raft, and resume
//! the view (installing the recovered order everywhere) only after the marker commits.

impl super::super::model::cluster::FastPathWorld {
    /// Agree recovery when the coordinator is paused, its no-op is committed, and a quorum
    /// reported.
    pub(in super::super) fn progress_recovery(&mut self, node: usize) {
        let replica = &self.nodes[node];
        let Some(view) = replica
            .coordinator
            .as_ref()
            .filter(|coordinator| {
                coordinator.gate.state().phase == molten_fastpath_core::succession::RecoveryPhase::Paused
            })
            .map(|coordinator| coordinator.view)
        else {
            return;
        };
        let is_noop_committed =
            replica.raft.log.iter().any(|entry| entry.term == view && entry.index <= replica.raft.commit_index);
        let reports: Vec<molten_fastpath_core::acceleration::recover::RecoveryReport> = if replica.reports_view == view
        {
            replica.reports.values().cloned().collect()
        } else {
            Vec::new()
        };
        if !is_noop_committed || reports.len() < self.quorums.majority {
            return;
        }
        let base_log: Vec<molten_fastpath_core::quorate::OperationIdentity> = self
            .catalog
            .command_projection(&replica.raft)
            .into_iter()
            .map(|index| self.workload[index].identity.clone())
            .collect();
        self.agree_recovery(node, view, &reports, &base_log);
    }

    fn agree_recovery(
        &mut self,
        node: usize,
        view: u64,
        reports: &[molten_fastpath_core::acceleration::recover::RecoveryReport],
        base_log: &[molten_fastpath_core::quorate::OperationIdentity],
    ) {
        let plan =
            match molten_fastpath_core::acceleration::recover::plan_recovery(reports, base_log, &self.recovery_quorums)
            {
                Ok(plan) => plan,
                Err(issue) => return self.count(&format!("recovery-refused:{issue}")),
            };
        let evidence = molten_fastpath_core::acceleration::recover::RecoveryEvidence {
            reports,
            base_log,
            quorums: &self.recovery_quorums,
        };
        let Some(coordinator) = self.nodes[node].coordinator.as_mut() else {
            return;
        };
        if let Err(issue) = coordinator.gate.agree(&plan, evidence) {
            return self.count(&format!("gate-refused:{issue}"));
        }
        coordinator.marker = Some(plan.marker);
        let ordered: Vec<usize> =
            plan.ordered.iter().filter_map(|operation| self.operation_index(&operation.command_ref)).collect();
        self.evidence.agreed.insert(view, ordered.clone());
        self.count("recovery-agreed");
        for operation in ordered {
            self.propose(node, operation);
        }
        if self.has_defect(super::super::model::config::FastPathDefect::ResumeBeforeMarker) {
            if let Some(coordinator) = self.nodes[node].coordinator.as_mut() {
                coordinator.is_resumed_early = true;
            }
            let recovered = self.agreed_order(node);
            self.install_everywhere(node, view, &recovered);
        } else {
            self.propose_marker(node);
        }
    }

    /// The coordinator's agreed order (base log and recovered commands) by workload index.
    fn agreed_order(&self, node: usize) -> Vec<usize> {
        self.nodes[node].coordinator.as_ref().map_or_else(Vec::new, |coordinator| {
            coordinator
                .gate
                .recovered()
                .iter()
                .filter_map(|operation| self.operation_index(&operation.command_ref))
                .collect()
        })
    }

    fn install_everywhere(&mut self, node: usize, view: u64, recovered: &[usize]) {
        self.broadcast(node, &super::super::model::wire::Payload::Install {
            view,
            recovered: recovered.to_vec(),
        });
        self.install_view(node, node, view, recovered);
    }

    /// Apply one committed entry at `node`: the application ledger, the acceptance log's in-flight
    /// window, and the leader's recovery gate and marker.
    pub(in super::super) fn apply_committed(&mut self, node: usize, entry: &molten_raft_core::model::ReplicatedEntry) {
        match self.catalog.role(entry) {
            super::super::model::membership::EntryRole::Command(operation) => self.apply_command(node, operation),
            super::super::model::membership::EntryRole::Marker { view } => self.commit_marker(node, view),
            super::super::model::membership::EntryRole::Other => {}
        }
    }

    fn apply_command(&mut self, node: usize, operation: usize) {
        let identity = self.workload[operation].identity.clone();
        let replica = &mut self.nodes[node];
        let applied = replica.application.converge(&identity);
        replica.log.observe_committed(&identity);
        if applied.is_ok_and(|outcome| outcome.is_applied) {
            replica.applied.push(operation);
        }
        let gate = replica.coordinator.as_mut().map(|coordinator| coordinator.gate.observe_base_commit(&identity));
        if let Some(Err(issue)) = gate {
            self.count(&format!("gate-refused:{issue}"));
        }
    }

    fn commit_marker(&mut self, node: usize, view: u64) {
        let Some(coordinator) = self.nodes[node].coordinator.as_mut().filter(|coordinator| coordinator.view == view)
        else {
            return;
        };
        let Some(marker) = coordinator.marker else {
            return;
        };
        let recovered = coordinator.gate.commit_marker(&marker).and_then(|()| {
            let recovered = coordinator.gate.recovered().to_vec();
            coordinator.gate.resume(view).map(|()| recovered)
        });
        let is_resumed_early = coordinator.is_resumed_early;
        match recovered {
            Err(issue) => self.count(&format!("gate-refused:{issue}")),
            Ok(_) if is_resumed_early => self.count("marker-after-early-resume"),
            Ok(recovered) => {
                self.count("recovery-marker-committed");
                let order: Vec<usize> =
                    recovered.iter().filter_map(|operation| self.operation_index(&operation.command_ref)).collect();
                self.install_everywhere(node, view, &order);
            }
        }
    }
}
