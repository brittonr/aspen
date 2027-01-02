use super::*;
impl ReplicaLedger {
    pub fn new(plan: &ReplicaStartPlan) -> crate::failures::Result<Self> {
        Self::with_capacity(plan, MAX_REPLICA_EVIDENCE_RECORDS)
    }

    pub(in super::super) fn with_capacity(plan: &ReplicaStartPlan, record_cap: usize) -> crate::failures::Result<Self> {
        if record_cap == 0 || record_cap > MAX_REPLICA_EVIDENCE_RECORDS {
            return Err(crate::failures::Failure::invalid_harness(
                "live Raft evidence capacity is outside its static bound",
            ));
        }
        crate::codec::validate_content_ref(&plan.state.profile.group_binding_ref)?;
        let mut ledger = Self {
            group_binding_ref: plan.state.profile.group_binding_ref.clone(),
            service_generation: plan.state.profile.service_generation,
            node_id: plan.state.node_id.clone(),
            record_cap,
            next_sequence: 1,
            records: Vec::with_capacity(record_cap),
            suppressed_heartbeat_count: 0,
            saturated: false,
            diagnostic: None,
            transport_diagnostic: None,
        };
        ledger.record(
            ReplicaKind::GroupAdmission,
            TermNumber(plan.state.current_term),
            INITIAL_COMMIT_INDEX,
            plan.state.profile.group_binding_ref.clone(),
        )?;
        ledger.record(
            ReplicaKind::Configuration,
            TermNumber(plan.state.profile.fencing_epoch),
            plan.state.membership.config_epoch,
            plan.state.membership.membership_ref.clone(),
        )?;
        if plan.initial_effects.iter().any(|effect| {
            matches!(effect, ReplicaEffect::RestoreApplicationSnapshot { .. } | ReplicaEffect::ApplyCommitted { .. })
        }) {
            let source_ref = plan
                .state
                .snapshot
                .as_ref()
                .map_or_else(|| plan.state.profile.group_binding_ref.clone(), |snapshot| snapshot.snapshot_ref.clone());
            ledger.record(
                ReplicaKind::Recovery,
                TermNumber(plan.state.current_term),
                plan.state.commit_index,
                source_ref,
            )?;
        }
        debug_assert!(ledger.records.len() >= 2);
        debug_assert!(ledger.records.len() <= record_cap);
        Ok(ledger)
    }

    pub fn records(&self) -> &[ReplicaRecord] {
        &self.records
    }

    pub const fn suppressed_heartbeat_count(&self) -> u64 {
        self.suppressed_heartbeat_count
    }

    pub const fn saturated(&self) -> bool {
        self.saturated
    }

    pub fn diagnostic(&self) -> Option<&str> {
        self.diagnostic.as_deref()
    }

    pub fn observe(
        &mut self,
        before: &ReplicaState,
        event: &ReplicaEvent,
        outcome: &ReplicaExecutionOutcome,
    ) -> crate::failures::Result<()> {
        let records_before = self.records.len();
        match outcome {
            ReplicaExecutionOutcome::Applied(executed) => {
                self.observe_transport(&executed.next, &executed.observations, &executed.transport_failures)?;
                self.observe_applied(before, event, executed)?;
            }
            ReplicaExecutionOutcome::Denied { diagnostic, .. } => {
                self.record_failure(before, FailureClass("denied"), diagnostic)?;
            }
            ReplicaExecutionOutcome::Failed(failed) => {
                self.observe_transport(before, &failed.completed, &failed.transport_failures)?;
                self.record_failure(before, FailureClass(failed.failed_kind.as_str()), &failed.diagnostic)?;
            }
        }
        if matches!(event, ReplicaEvent::HeartbeatTimeout) && self.records.len() == records_before {
            self.suppressed_heartbeat_count = self.suppressed_heartbeat_count.checked_add(1).ok_or_else(|| {
                crate::failures::Failure::invalid_harness("live Raft suppressed heartbeat count overflow")
            })?;
        }
        debug_assert!(self.records.len() >= records_before);
        debug_assert!(self.records.len() <= self.record_cap);
        Ok(())
    }

    pub fn note_internal_error(&mut self, diagnostic: String) {
        self.diagnostic = Some(diagnostic);
    }

    pub fn aggregate_health(
        &self,
        state: &ReplicaState,
        claim: ProductionClaim,
    ) -> crate::failures::Result<ReplicaAggregateHealth> {
        health::aggregate(self, state, claim.is_admitted())
    }

    pub(in super::super) fn observe_transport(
        &mut self,
        state: &ReplicaState,
        completed: &[ReplicaEffectObservation],
        failures: &[ReplicaSendFailureObservation],
    ) -> crate::failures::Result<()> {
        if let Some(failure) = failures.first() {
            self.transport_diagnostic = Some(failure.diagnostic.clone());
        } else if completed.iter().any(|observation| observation.kind == ReplicaEffectKind::Send) {
            // Local-only events cannot establish that an unavailable peer recovered.
            self.transport_diagnostic = None;
        }
        for failure in failures {
            let class = format!("send:{}", failure.sequence);
            self.record_failure(state, FailureClass(&class), &failure.diagnostic)?;
        }
        Ok(())
    }

    fn observe_applied(
        &mut self,
        before: &ReplicaState,
        event: &ReplicaEvent,
        executed: &ExecutedReplicaTransition,
    ) -> crate::failures::Result<()> {
        if executed.next.commit_index > before.commit_index && executed.next.role == ReplicaRole::Leader {
            let source_ref = required_observation_ref(&executed.observations, ReplicaEffectKind::PersistCommit)?;
            let quorum = commit_quorum(&executed.next, source_ref.clone())?;
            self.record_with_quorum(
                ReplicaKind::Commit,
                TermNumber(executed.next.current_term),
                executed.next.commit_index,
                source_ref,
                Some(quorum),
            )?;
        }
        self.record_read_currentness(before, event, executed)?;
        if executed.next.snapshot != before.snapshot {
            let source_ref = executed
                .next
                .snapshot
                .as_ref()
                .ok_or_else(|| {
                    crate::failures::Failure::invalid_harness("live Raft snapshot evidence lost its snapshot")
                })?
                .snapshot_ref
                .clone();
            self.record(
                ReplicaKind::Snapshot,
                TermNumber(executed.next.current_term),
                executed.next.last_applied,
                source_ref,
            )?;
        }
        debug_assert!(executed.next.commit_index >= before.commit_index);
        debug_assert!(self.records.len() <= self.record_cap);
        Ok(())
    }

    fn record_read_currentness(
        &mut self,
        before: &ReplicaState,
        event: &ReplicaEvent,
        executed: &ExecutedReplicaTransition,
    ) -> crate::failures::Result<()> {
        let Some(source_ref) = observation_ref(&executed.observations, ReplicaEffectKind::ReadOutcome) else {
            return Ok(());
        };
        let Some((read_index, quorum)) = read_quorum(before, event, source_ref.clone())? else {
            return Ok(());
        };
        self.record_with_quorum(
            ReplicaKind::ReadCurrentness,
            TermNumber(executed.next.current_term),
            read_index,
            source_ref,
            Some(quorum),
        )
    }

    fn record_failure(
        &mut self,
        state: &ReplicaState,
        class: FailureClass<'_>,
        diagnostic: &str,
    ) -> crate::failures::Result<()> {
        let source_ref = crate::codec::canonical_hash(&crate::codec::record("raft-failure-source-v1", vec![
            crate::codec::string(class.0),
            crate::codec::string(diagnostic),
        ]))?;
        self.record(ReplicaKind::Failure, TermNumber(state.current_term), state.commit_index, source_ref)
    }

    fn record(
        &mut self,
        kind: ReplicaKind,
        term: TermNumber,
        index: u64,
        source_ref: String,
    ) -> crate::failures::Result<()> {
        self.record_with_quorum(kind, term, index, source_ref, None)
    }

    fn record_with_quorum(
        &mut self,
        kind: ReplicaKind,
        term: TermNumber,
        index: u64,
        source_ref: String,
        quorum: Option<ValidatedReplicaQuorum>,
    ) -> crate::failures::Result<()> {
        crate::codec::validate_content_ref(&source_ref)?;
        if self.records.len() == self.record_cap {
            self.saturated = true;
            return Ok(());
        }
        let sequence = self.next_sequence;
        let quorum_evidence_ref = quorum.as_ref().map(|evidence| evidence.evidence_ref.clone());
        let quorum_members = quorum.map_or_else(Vec::new, |evidence| evidence.acknowledgement_members);
        let quorum_value = quorum_evidence_ref.as_deref().map_or_else(
            || crate::codec::record("none", Vec::new()),
            |reference| crate::codec::record("some", vec![crate::codec::string(reference)]),
        );
        let evidence_ref = crate::codec::canonical_hash(&crate::codec::record("raft-selected-evidence-v2", vec![
            crate::codec::string(&self.group_binding_ref),
            crate::codec::u64_value(self.service_generation),
            crate::codec::string(&self.node_id),
            crate::codec::u64_value(sequence),
            crate::codec::string(kind.as_str()),
            crate::codec::u64_value(term.0),
            crate::codec::u64_value(index),
            crate::codec::string(&source_ref),
            quorum_value,
            crate::codec::sequence(quorum_members.iter().map(crate::codec::string).collect()),
        ]))?;
        self.records.push(ReplicaRecord {
            sequence,
            kind,
            term: term.0,
            index,
            source_ref,
            quorum_evidence_ref,
            quorum_members,
            evidence_ref,
        });
        self.next_sequence = self
            .next_sequence
            .checked_add(1)
            .ok_or_else(|| crate::failures::Failure::invalid_harness("live Raft evidence sequence overflow"))?;
        debug_assert!(self.records.len() <= self.record_cap);
        debug_assert!(self.next_sequence > sequence);
        Ok(())
    }
}

struct FailureClass<'a>(&'a str);
struct TermNumber(u64);

pub(super) fn observation_ref(observations: &[ReplicaEffectObservation], kind: ReplicaEffectKind) -> Option<String> {
    observations
        .iter()
        .find(|observation| observation.kind == kind)
        .map(|observation| observation.evidence_ref.clone())
}

pub(super) fn required_observation_ref(
    observations: &[ReplicaEffectObservation],
    kind: ReplicaEffectKind,
) -> crate::failures::Result<String> {
    observation_ref(observations, kind).ok_or_else(|| {
        crate::failures::Failure::invalid_harness("live Raft selected evidence lacks its effect observation")
    })
}
