//! Following the base log: each newly committed entry, in index order, converges into the
//! committed-command ledger, releases its acceptance's in-flight slot, advances the recovery gate,
//! and settles the leader's waiting submission. Positions come from the command sequence, never
//! from Raft indexes: election no-ops and recovery markers are not commands.

type Phase = molten_fastpath_core::succession::RecoveryPhase;
type Issue = molten_fastpath_core::succession::RecoveryIssue;

impl<D: super::AcceptanceDurability, B: super::ProposalBuffer, R: super::FastPathRouter>
    super::FastPathReplica<D, B, R>
{
    /// Observe the base replica: term and leadership first, then each newly committed entry in
    /// index order, then the leader's recovery and held work.
    // r[impl molten.consensus.fast_path_acceleration.recovery]
    pub fn observe_origin(&mut self, base: &super::super::OriginView) -> crate::failures::Result<()> {
        if base.is_gap {
            self.set_fault(super::FastPathFault::CompactedBeforeObserved);
        }
        self.observe_view(base)?;
        for entry in &base.committed {
            self.observe_commit(entry)?;
            self.observed_index = entry.index;
        }
        if self.lead.is_some() {
            super::leader::recover::advance_term(self, base)?;
        }
        Ok(())
    }

    fn observe_commit(&mut self, entry: &super::Entry) -> crate::failures::Result<()> {
        if entry.is_leader_noop() {
            return Ok(());
        }
        if entry.command_schema_ref == self.marker_schema_ref {
            return self.observe_marker(entry);
        }
        if self.anchored.len() <= super::super::framing::codec::MAX_FAST_PATH_VIEW_OPERATIONS {
            self.anchored.push(entry.clone());
        }
        let Some((operation, _)) = self.known.get(&entry.request_ref).cloned() else {
            self.observe_gate_commit(None);
            super::leader::settle::deliver_original(self, &entry.request_ref);
            return Ok(());
        };
        match self.committed.converge(&operation) {
            Ok(outcome) if outcome.is_duplicate_suppressed => {
                self.counters.duplicates_suppressed = self.counters.duplicates_suppressed.saturating_add(1);
            }
            Ok(_) => {}
            Err(_) => self.set_fault(super::FastPathFault::Ledger),
        }
        self.log.observe_committed(&operation);
        self.observe_gate_commit(Some(&operation));
        super::leader::settle::deliver_original(self, &entry.request_ref);
        debug_assert!(!entry.is_leader_noop());
        debug_assert_ne!(entry.command_schema_ref, self.marker_schema_ref);
        Ok(())
    }

    /// The base engine answered a proposal with a commit inside its duplicate window: the request
    /// committed before this shell observed it, so it converges as committed here and now.
    pub(super) fn observe_already_committed(&mut self, request_ref: &str) {
        let Some((operation, _)) = self.known.get(request_ref).cloned() else {
            return super::leader::settle::deliver_original(self, request_ref);
        };
        if self.committed.converge(&operation).is_err() {
            self.set_fault(super::FastPathFault::Ledger);
        }
        self.observe_gate_commit(Some(&operation));
        super::leader::settle::deliver_original(self, request_ref);
    }

    /// Feed one committed command to the recovery gate. While a recovery is agreed only its next
    /// recovered command may commit; anything else is new-view work before the marker, which the
    /// shell never proposes, so the gate refuses it and fast attempts stop.
    fn observe_gate_commit(&mut self, operation: Option<&super::Operation>) {
        if self.gate.state().phase != Phase::Agreed {
            return;
        }
        let Some(operation) = operation else {
            return self.set_fault(super::FastPathFault::Recovery(Issue::NewViewWorkBeforeResume));
        };
        if let Err(issue) = self.gate.observe_base_commit(operation) {
            return self.set_fault(super::FastPathFault::Recovery(issue));
        }
        self.counters.recovered = self.counters.recovered.saturating_add(1);
        super::leader::recover::drain_duplicates(self);
    }
}
