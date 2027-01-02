use super::*;
impl<'a, C: crate::fabric_time::TimerClockAdapter> super::super::Consumer<'a, C> {
    pub fn open(input: super::super::Open<'a, '_, C>) -> crate::failures::Result<Self> {
        let super::super::Open {
            storage,
            engine_epoch,
            configuration,
            owner,
            placement,
            delivery,
            signing,
        } = input;
        if !validate_entity_key(&configuration.actor_key).is_empty()
            || !validate_entity_profile(&configuration.profile).is_empty()
        {
            return Err(super::super::invalid("native actor configuration is invalid"));
        }
        if configuration.profile.delivery_profile_ref != delivery.delivery_manifest_ref()
            || configuration.profile.time_profile_ref != delivery.time_profile_ref()
        {
            return Err(super::super::invalid("native actor delivery/time profile was silently substituted"));
        }
        let store = crate::addressable_actor::Local::open(storage, engine_epoch).map_err(problem)?;
        debug_assert_eq!(configuration.profile.delivery_profile_ref, delivery.delivery_manifest_ref());
        debug_assert_eq!(configuration.profile.time_profile_ref, delivery.time_profile_ref());
        Ok(Self {
            configuration,
            owner,
            placement,
            delivery,
            signing,
            store,
            engine_epoch,
        })
    }

    /// Bootstrap actor metadata only from the actual admitted drained native checkpoint.
    /// This does not install a manifest, choose placement or start a callback.
    pub fn initialize(
        &mut self,
        logical_tick: u64,
    ) -> crate::failures::Result<crate::addressable_actor::PublishedState> {
        let key = identify_entity_key(&self.configuration.actor_key);
        if self.store.load(&key).map_err(problem)?.is_some() {
            return Err(super::super::invalid("actor is already initialized"));
        }
        let input_ref = crate::codec::canonical_hash(&crate::codec::record("native-actor-initialize-v1", vec![
            crate::codec::string(&key),
            crate::codec::string(identify_entity_profile(&self.configuration.profile)),
        ]))?;
        let observed =
            super::super::binding::observe(self.owner, self.signing, self.placement, super::super::binding::Input {
                configuration: self.configuration,
                input_ref: &input_ref,
                logical_tick,
            })?;
        if observed.instance.lifecycle.phase != crate::system_extension::LifecyclePhase::Drained {
            return Err(super::super::invalid(
                "native actor must be checkpointed and drained before metadata initialization",
            ));
        }
        super::super::prepare(
            self.signing,
            self.owner,
            crate::node_service_hosting::native::actor::Input::CheckpointValue(&key),
            logical_tick,
        )?;
        let checkpoint = self.owner.actor_checkpoint_value(&key, logical_tick)?;
        let counter = crate::addressable_actor::counter::State::decode(&checkpoint.bytes)?;
        if counter.actor_key_ref != key
            || observed.instance.checkpoint_ref.as_deref() != Some(checkpoint.value_ref.as_str())
        {
            return Err(super::super::invalid("native checkpoint does not bind the selected actor key"));
        }
        let mut state = EntityLedger::dormant(
            &key,
            identify_entity_profile(&self.configuration.profile),
            &observed.instance.manifest_ref,
            &observed.assignment.assignment_ref,
            observed.instance.lifecycle.generation.get(),
        );
        state.checkpoint_ref = Some(checkpoint.value_ref.clone());
        state.durable_state_ref = Some(checkpoint.value_ref);
        let next = crate::addressable_actor::PublishedState::from_state(state);
        let result = self
            .store
            .compare_and_commit(&crate::addressable_actor::CommitRequest {
                actor_key_ref: key,
                expected: crate::addressable_actor::ExpectedState {
                    state_ref: None,
                    revision: 0,
                },
                next: next.clone(),
                requested_engine_epoch: self.engine_epoch,
            })
            .map_err(problem)?;
        if result.disposition != crate::addressable_actor::CommitDisposition::Applied
            || !result.currentness.is_current()
            || result.durability != crate::addressable_actor::DurabilityOutcome::Durable
        {
            return Err(super::super::invalid("native actor initialization was not confirmed current and durable"));
        }
        debug_assert_eq!(result.disposition, crate::addressable_actor::CommitDisposition::Applied);
        debug_assert!(!next.state_ref.is_empty());
        Ok(next)
    }

    pub fn fence(&mut self, logical_tick: u64) -> crate::failures::Result<super::super::Fence> {
        let key = identify_entity_key(&self.configuration.actor_key);
        let current = self
            .store
            .load(&key)
            .map_err(problem)?
            .ok_or_else(|| super::super::invalid("actor is not initialized"))?;
        let observed =
            super::super::binding::observe(self.owner, self.signing, self.placement, super::super::binding::Input {
                configuration: self.configuration,
                input_ref: &current.state_ref,
                logical_tick,
            })?;
        debug_assert!(!key.is_empty());
        debug_assert!(!current.state_ref.is_empty());
        Ok(super::super::Fence {
            actor_key_ref: key,
            placement_ref: current.state.placement_ref,
            generation: current.state.extension_generation,
            incarnation: observed.instance.lifecycle.incarnation.get(),
            lifecycle_sequence: current.state.lifecycle_sequence,
            expected: crate::addressable_actor::ExpectedState {
                state_ref: Some(current.state_ref),
                revision: current.revision,
            },
        })
    }

    pub fn apply(
        &mut self,
        input: super::super::Apply<'_>,
    ) -> crate::failures::Result<crate::addressable_actor::Outcome> {
        let super::super::Apply {
            fence,
            operation_id,
            mut operation,
            logical_tick,
            work,
            acknowledgement,
        } = input;
        let input_ref = operation_input(fence, operation_id, &operation)?;
        let observed =
            super::super::binding::observe(self.owner, self.signing, self.placement, super::super::binding::Input {
                configuration: self.configuration,
                input_ref: &input_ref,
                logical_tick,
            })?;
        if observed.instance.lifecycle.incarnation.get() != fence.incarnation {
            return Err(super::super::invalid("stale native actor incarnation"));
        }
        self.populate_idle_sleep(&mut operation, observed.instance.unresolved.len())?;
        let host = observed.host(self.configuration);
        self.validate_survival(&operation, logical_tick)?;
        let proof = self.validate_operation(&operation, work, acknowledgement)?;
        let request = EntityCall {
            schema: ACTOR_REQUEST_SCHEMA.to_string(),
            operation_id: operation_id.to_string(),
            actor_key_ref: fence.actor_key_ref.clone(),
            placement_ref: fence.placement_ref.clone(),
            extension_generation: fence.generation,
            expected_lifecycle_sequence: fence.lifecycle_sequence,
            logical_tick,
            admission: admission(self.configuration, &host, fence, observed),
            operation,
        };
        let mut effects = super::super::effects::Executor {
            configuration: self.configuration,
            owner: self.owner,
            placement: self.placement,
            delivery: self.delivery,
            signing: self.signing,
            prepared_incarnation: None,
            work,
            acknowledgement,
            commit: proof.as_ref(),
            logical_tick,
        };
        let outcome = crate::addressable_actor::apply_request(
            &mut self.store,
            &mut effects,
            &mut Status,
            &crate::addressable_actor::Request {
                profile: &self.configuration.profile,
                actor_key: &self.configuration.actor_key,
                host_binding: &host,
                expected: fence.expected.clone(),
                request: &request,
                requested_engine_epoch: self.engine_epoch,
            },
        )
        .map_err(problem)?;
        if crate::addressable_actor::public_outcome(&outcome) == crate::addressable_actor::PublicOutcome::Applied {
            let ingress_ref = work.map(|item| item.ingress.request_ref.as_str());
            self.retain_applied_completion(request, &outcome, ingress_ref, acknowledgement)?;
        }
        debug_assert!(!outcome.receipt.receipt_ref.is_empty());
        debug_assert!(!outcome.final_state.state_ref.is_empty());
        Ok(outcome)
    }

    fn populate_idle_sleep(
        &self,
        operation: &mut EntityOperation,
        unresolved_count: usize,
    ) -> crate::failures::Result<()> {
        if let EntityOperation::IdleSleep {
            pending_mailbox_items,
            unresolved_effects,
            ..
        } = operation
        {
            *pending_mailbox_items = self.delivery.pending_items(&self.configuration.queue_id)?;
            *unresolved_effects = u32::try_from(unresolved_count)
                .map_err(|_| super::super::invalid("native unresolved operation count exceeds actor bound"))?;
        }
        Ok(())
    }

    fn retain_applied_completion(
        &mut self,
        request: EntityCall,
        outcome: &crate::addressable_actor::Outcome,
        ingress_ref: Option<&str>,
        acknowledgement: Option<&molten_core::coordination_delivery::DispatchCall>,
    ) -> crate::failures::Result<()> {
        let ingress_ref =
            ingress_ref.ok_or_else(|| super::super::invalid("successful completion lost original native ingress"))?;
        let acknowledgement = acknowledgement
            .ok_or_else(|| super::super::invalid("successful completion lost original acknowledgement"))?;
        self.store
            .retain_completion(&crate::addressable_actor::store::completion::Evidence {
                ingress_ref: ingress_ref.to_owned(),
                actor_key_ref: request.actor_key_ref,
                operation: request.operation,
                acknowledgement: acknowledgement.clone(),
                receipt_bytes: outcome.receipt.bytes.clone(),
                receipt_ref: outcome.receipt.receipt_ref.clone(),
            })
            .map_err(problem)
    }
}
