use super::super::*;

struct Batch {
    next: State,
    reference: StateRef,
    outcomes: Vec<preserves::IOValue>,
}

// r[impl molten.collaboration_scope.membership_currentness]
// r[impl molten.collaboration_scope.resource_binding]
impl crate::fabric_consistency::raft::CommittedBatchHandler for Application {
    fn restore_snapshot(
        &mut self,
        snapshot: &crate::fabric_consistency::raft::SnapshotRestore,
    ) -> crate::failures::Result<String> {
        if self.reference.as_str() == snapshot.application_state_ref {
            return crate::codec::canonical_hash(&self.status());
        }
        let value = self
            .values
            .materialize(&snapshot.application_state_ref, MAX_RECORD_BYTES)
            .map_err(|_| denied(Denial::Uncertain))?;
        let loaded = parse_state(&crate::codec::parse_canonical_bytes(&value.bytes)?)?;
        let reference = validated_state_ref(&loaded)?;
        if reference.as_str() != snapshot.application_state_ref
            || loaded.currentness.service_generation != self.state.currentness.service_generation
        {
            return Err(denied(Denial::Stale));
        }
        let receipt = receipt_value(self, &reference, &loaded, &[], Vec::new());
        let receipt_ref = self.store.commit(&self.reference, &loaded, &receipt)?;
        self.state = loaded;
        self.reference = reference;
        debug_assert_eq!(self.reference.as_str(), snapshot.application_state_ref);
        debug_assert!(!receipt_ref.is_empty());
        Ok(receipt_ref)
    }

    /// Every batch, a batch of leader no-ops alone included, advances `committed_index` to the
    /// batch's last log index, so it stays equal to the Raft applied index that the currentness
    /// check compares it with.
    fn apply_batch(
        &mut self,
        batch: &crate::fabric_consistency::raft::CommittedBatch,
    ) -> crate::failures::Result<String> {
        if batch.commands.len() > MAX_OPERATIONS {
            return Err(denied(Denial::Bound));
        }
        let plan = self.plan_committed(batch)?;
        if plan.next == self.state {
            return self.replayed_result(&batch.commands);
        }
        let receipt = receipt_value(self, &plan.reference, &plan.next, &batch.commands, plan.outcomes);
        let receipt_ref = self.store.commit(&self.reference, &plan.next, &receipt)?;
        self.state = plan.next;
        self.reference = plan.reference;
        self.publish_value(&state_value(&self.state))?;
        self.publish_value(&receipt)?;
        Ok(receipt_ref)
    }
}

impl Application {
    fn plan_committed(
        &mut self,
        batch: &crate::fabric_consistency::raft::CommittedBatch,
    ) -> crate::failures::Result<Batch> {
        let mut plan = Batch {
            next: self.state.clone(),
            reference: self.reference.clone(),
            outcomes: Vec::with_capacity(batch.commands.len()),
        };
        let mut previous_index = None;
        for committed in &batch.commands {
            if previous_index.is_some_and(|index| committed.log_index <= index)
                || committed.log_index > batch.last_index
            {
                return Err(denied(Denial::Domain));
            }
            previous_index = Some(committed.log_index);
            let outcome = self.plan_command(&mut plan.next, &plan.reference, committed)?;
            plan.reference = validated_state_ref(&plan.next)?;
            plan.outcomes.push(crate::codec::record("collaboration-command-outcome-v1", vec![
                crate::codec::string(&committed.command.request_ref),
                crate::codec::string(outcome),
            ]));
        }
        if batch.last_index > plan.next.currentness.committed_index {
            plan.next.currentness.committed_index = batch.last_index;
            plan.reference = validated_state_ref(&plan.next)?;
        }
        debug_assert_eq!(plan.outcomes.len(), batch.commands.len());
        debug_assert!(plan.next.currentness.committed_index >= batch.last_index);
        Ok(plan)
    }

    /// Plan one command at its log index. A command at or below `committed_index` was applied
    /// before (a redelivery or a restart replay) and keeps its stored result.
    fn plan_command(
        &mut self,
        next: &mut State,
        reference: &StateRef,
        committed: &crate::fabric_consistency::raft::CommittedCommand,
    ) -> crate::failures::Result<&'static str> {
        let command = &committed.command;
        if command.command_schema_ref != command_schema_ref()? {
            return Err(denied(Denial::Domain));
        }
        let value = self.materialize_command(&command.command_ref)?;
        let (request, decisions) = super::super::codec::command::parse_proposal(&value)?;
        if request.reference.as_str() != command.request_ref {
            return Err(denied(Denial::Domain));
        }
        let has_result = self.store.has_result(&command.request_ref)?;
        if committed.log_index <= next.currentness.committed_index {
            return if has_result {
                Ok("duplicate")
            } else {
                Err(denied(Denial::Stale))
            };
        }
        let outcome = if has_result {
            "duplicate"
        } else {
            match preview_mutation(next, reference, &request, &decisions) {
                Ok(MutationPlan::Apply(applied)) => {
                    *next = applied;
                    "applied"
                }
                Ok(MutationPlan::Duplicate(_)) => "duplicate",
                // An ordered but stale/conflicting command is a denied collaboration transition,
                // not a failed Raft application. Only engine progress advances; scope/binding
                // state stays put.
                Err(reason) => reason.as_str(),
            }
        };
        next.currentness.committed_index = committed.log_index;
        debug_assert_eq!(next.currentness.committed_index, committed.log_index);
        debug_assert!(!outcome.is_empty());
        Ok(outcome)
    }

    fn replayed_result(
        &self,
        commands: &[crate::fabric_consistency::raft::CommittedCommand],
    ) -> crate::failures::Result<String> {
        if let [committed] = commands {
            return self.store.result(&committed.command.request_ref);
        }
        let results = commands
            .iter()
            .map(|committed| self.store.result(&committed.command.request_ref).map(crate::codec::string))
            .collect::<crate::failures::Result<Vec<_>>>()?;
        crate::codec::canonical_hash(&crate::codec::record("collaboration-idempotent-batch-v1", results))
    }
}

fn receipt_value(
    application: &Application,
    after: &StateRef,
    state: &State,
    commands: &[crate::fabric_consistency::raft::CommittedCommand],
    outcomes: Vec<preserves::IOValue>,
) -> preserves::IOValue {
    crate::codec::record("collaboration-commit-receipt-v1", vec![
        crate::codec::string(application.reference.as_str()),
        crate::codec::string(after.as_str()),
        currentness_value(&state.currentness),
        crate::codec::string("machine-loss-durable"),
        crate::codec::sequence(
            commands.iter().map(|committed| crate::codec::string(&committed.command.request_ref)).collect(),
        ),
        crate::codec::record("collaboration-durability-profile-v1", vec![
            crate::codec::string(application.store.profile_ref()),
            crate::codec::string(application.store.mode()),
            crate::codec::string("not-exactly-once-or-global-revocation-or-confidentiality-or-release-proof"),
        ]),
        crate::codec::sequence(outcomes),
    ])
}
