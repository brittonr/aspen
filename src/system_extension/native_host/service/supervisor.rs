use super::*;

impl<P, J> Supervisor<P, J>
where
    P: crate::fabric_execution::ExecutionFabricPort,
    J: NativeHostJournal,
{
    // r[impl molten.system_extension.native_host.profile]
    // r[impl molten.system_extension.native_host.operator]
    pub fn install(
        admission: AdmissionSet,
        port: P,
        journal: std::sync::Arc<std::sync::Mutex<J>>,
        values: SharedCallbackValuePort,
        template: ExecutionTemplate,
    ) -> std::result::Result<Self, Failure> {
        let AdmissionSet {
            profile,
            executable,
            admitted,
        } = admission;
        if admitted.manifest().execution_profile != ExecutionProfile::NativeProcess {
            return Err(Failure::Host("native service manifest does not select native-process".to_string()));
        }
        if admitted.manifest_ref() != executable.executable.manifest_ref {
            return Err(Failure::Host("native executable evidence does not match the admitted manifest".to_string()));
        }
        let instance = std::sync::Arc::new(std::sync::Mutex::new(initial_instance(&profile, &executable, &admitted)));
        let record = lock_instance(&instance)?.clone();
        save_shared(&journal, &record)?;
        let executor = Process::new(port, journal.clone(), values, instance.clone(), template)
            .map_err(|error| Failure::Host(format!("native executor construction failed: {error:?}")))?;
        let host = Dispatcher::new(admitted, executor)?;
        debug_assert_eq!(record.manifest_ref, host.manifest().manifest_ref());
        debug_assert_eq!(host.manifest().manifest().execution_profile, ExecutionProfile::NativeProcess);
        Ok(Self {
            profile,
            executable,
            journal,
            instance,
            host,
        })
    }

    // r[impl molten.system_extension.native_host.recovery]
    pub fn from_recovered(
        admission: AdmissionSet,
        executor: Process<P, J>,
        journal: std::sync::Arc<std::sync::Mutex<J>>,
        instance: std::sync::Arc<std::sync::Mutex<GuestInstanceRecord>>,
    ) -> std::result::Result<Self, Failure> {
        let AdmissionSet {
            profile,
            executable,
            admitted,
        } = admission;
        let restored = lock_instance(&instance)?.clone();
        admit_guest_instance_restore(&profile, &executable, &restored).map_err(Failure::Admission)?;
        if restored.manifest_ref != admitted.manifest_ref() {
            return Err(Failure::Host(
                "durable native instance manifest differs from the admitted manifest".to_string(),
            ));
        }
        debug_assert_eq!(restored.manifest_ref, admitted.manifest_ref());
        let host = Dispatcher::from_recovered_state(admitted, executor, RecoveredState {
            state: restored.lifecycle.clone(),
            usage: restored.usage,
            invocation_sequence: restored.callback_sequence,
            event_sequence: restored.event_sequence,
            semantic_state_ref: restored.state_ref.clone(),
            last_lifecycle_ref: restored.evidence_refs.last().cloned(),
        })?;
        debug_assert_eq!(host.manifest().manifest_ref(), restored.manifest_ref);
        Ok(Self {
            profile,
            executable,
            journal,
            instance,
            host,
        })
    }

    pub fn host(&self) -> &Dispatcher<Process<P, J>> {
        &self.host
    }

    pub fn executable(&self) -> &AdmittedGuestExecutable {
        &self.executable
    }

    pub fn host_mut(&mut self) -> &mut Dispatcher<Process<P, J>> {
        &mut self.host
    }

    pub fn instance(&self) -> std::result::Result<GuestInstanceRecord, Failure> {
        Ok(lock_instance(&self.instance)?.clone())
    }

    // r[impl molten.system_extension.native_host.operator]
    pub fn start(&mut self, logical_tick: u64) -> std::result::Result<ActivationArtifacts, Failure> {
        let artifacts = self.host.activate(logical_tick)?;
        self.sync_instance(true)?;
        Ok(artifacts)
    }

    // r[impl molten.system_extension.native_host.ingress]
    pub fn ingress(
        &mut self,
        ingress: &GuestIngressEnvelope,
        logical_tick: u64,
    ) -> std::result::Result<IngressResult, Failure> {
        let current = self.instance()?;
        let admission = admit_guest_ingress(&self.profile, &current, ingress).map_err(Failure::Admission)?;
        let operation = GuestOperationRecord {
            schema: NATIVE_OPERATION_SCHEMA.to_string(),
            operation_ref: ingress.request_ref.clone(),
            parent_ref: ingress.payload.value_ref.clone(),
            kind: GuestOperationKind::Ingress,
            generation: ingress.generation,
            state: GuestOperationState::IntentCommitted,
            terminal_ref: None,
            is_retry_permitted: false,
        };
        let with_intent =
            commit_guest_operation_intent(&self.profile, &current, operation).map_err(Failure::Admission)?;
        self.replace_instance(with_intent)?;
        if let Err(error) = self.host.executor_mut().publish_external_value(ExternalValuePublication {
            parent_ref: &ingress.request_ref,
            role: "ingress-payload",
            value: &ingress.payload,
        }) {
            let state = match &error {
                CallbackFailure::Value(failure) if failure.may_have_published() => GuestOperationState::Unknown,
                _ => GuestOperationState::Terminal,
            };
            let terminal_ref = (state == GuestOperationState::Terminal)
                .then(|| guest_identity_ref(&["native-ingress-publication-rejection-v2", &ingress.request_ref]));
            let next = observe_guest_operation(&self.instance()?, &ingress.request_ref, state, terminal_ref)
                .map_err(Failure::Admission)?;
            self.replace_instance(next)?;
            return Err(Failure::Executor(error));
        }
        let dispatch = self.host.dispatch_request(&ingress.payload.value_ref, DispatchBudget {
            accounted_bytes: ingress.accounted_bytes,
            logical_tick,
        })?;
        if let DispatchResult::Executed { receipt, .. } = &dispatch {
            let value = GuestCallbackValue {
                value_ref: receipt.receipt_ref.clone(),
                bytes: crate::codec::canonical_bytes(&receipt.value)?,
            };
            self.host
                .executor_mut()
                .publish_external_value(ExternalValuePublication {
                    parent_ref: &ingress.request_ref,
                    role: "ingress-callback-receipt",
                    value: &value,
                })
                .map_err(Failure::Executor)?;
        }
        let terminal_ref = match &dispatch {
            DispatchResult::Executed { receipt, .. } | DispatchResult::Failed { receipt, .. } => {
                receipt.receipt_ref.clone()
            }
            DispatchResult::Deferred { .. } => admission.acknowledgement_ref.clone(),
        };
        let terminal = observe_guest_operation(
            &self.instance()?,
            &ingress.request_ref,
            GuestOperationState::Terminal,
            Some(terminal_ref),
        )
        .map_err(Failure::Admission)?;
        self.replace_instance(terminal)?;
        self.sync_instance(true)?;
        debug_assert!(!ingress.request_ref.is_empty());
        debug_assert!(!admission.acknowledgement_ref.is_empty());
        Ok(IngressResult { admission, dispatch })
    }

    // r[impl molten.system_extension.native_host.effects]
    // r[impl molten.system_extension.native_host.intent]
    pub fn route_effects<E: FabricEffectPort + ?Sized>(
        &mut self,
        callback: &CallbackReceipt,
        delegate: &mut E,
    ) -> std::result::Result<Vec<EffectCompletion>, Failure> {
        let mut recording = IntentRecordingEffectPort {
            profile: &self.profile,
            journal: self.journal.clone(),
            instance: self.instance.clone(),
            delegate,
        };
        let completions = self.host.route_approved_effects(callback, &mut recording)?;
        self.sync_instance(true)?;
        Ok(completions)
    }

    // r[impl molten.system_extension.native_host.effect_completion]
    pub fn deliver_effect_completion(
        &mut self,
        completion: &EffectCompletion,
        logical_tick: u64,
    ) -> std::result::Result<DispatchResult, Failure> {
        let operation_ref = guest_identity_ref(&[
            "native-effect-operation-v2",
            &completion.request_ref,
            &completion.binding_ref,
            &completion.generation.to_string(),
        ]);
        let input = GuestEffectCompletionInput {
            completion_ref: completion.completion_ref.clone(),
            effect_ref: completion.request_ref.clone(),
            operation_ref,
            port_binding_ref: completion.binding_ref.clone(),
            generation: molten_core::system_extension::Generation::new(completion.generation),
        };
        let plan = admit_guest_effect_completion(&self.instance()?, &input).map_err(Failure::Admission)?;
        let completion_bytes = crate::codec::canonical_bytes(&completion.value)?;
        let completion_value = GuestCallbackValue {
            value_ref: completion.completion_ref.clone(),
            bytes: completion_bytes,
        };
        self.host
            .executor_mut()
            .publish_external_value(ExternalValuePublication {
                parent_ref: &input.operation_ref,
                role: "effect-completion",
                value: &completion_value,
            })
            .map_err(Failure::Executor)?;
        let completion_bytes = u64::try_from(completion_value.bytes.len())
            .map_err(|_| Failure::Host("effect completion byte count does not fit u64".to_string()))?;
        let dispatch = self.host.dispatch_message(&plan.payload_ref, DispatchBudget {
            accounted_bytes: completion_bytes,
            logical_tick,
        })?;
        if matches!(dispatch, DispatchResult::Executed { .. }) {
            let consumed = consume_guest_effect_completion(&self.instance()?, &input).map_err(Failure::Admission)?;
            self.replace_instance(consumed)?;
        }
        self.sync_instance(true)?;
        debug_assert!(!completion.completion_ref.is_empty());
        debug_assert!(completion_bytes > 0);
        Ok(dispatch)
    }

    // r[impl molten.system_extension.native_host.operator]
    pub fn checkpoint(&mut self, logical_tick: u64) -> std::result::Result<LifecycleReceipt, Failure> {
        let was_accepting_ingress = self.instance()?.is_accepting_ingress;
        let receipt = self.host.checkpoint(logical_tick)?;
        self.sync_instance(was_accepting_ingress)?;
        Ok(receipt)
    }

    // r[impl molten.system_extension.native_host.recovery]
    pub fn recover(&mut self, logical_tick: u64) -> std::result::Result<LifecycleReceipt, Failure> {
        let checkpoint = self.instance()?.checkpoint_ref.ok_or(Failure::MissingCheckpoint)?;
        let state = self.host.state();
        let event = LifecycleEvent::simple(LifecycleEventKind::BeginRecovery, state.generation, state.incarnation);
        let planned = plan_lifecycle_transition(
            state,
            &event,
            self.host.usage(),
            self.host.manifest().manifest().resources.max_restart_attempts,
        )
        .map_err(|issues| Failure::Host(format!("native recovery fence denied: {issues:?}")))?;
        // The callback process validates against the durable instance, not the
        // dispatcher's in-memory transition. Commit its new incarnation first.
        let mut next = self.instance()?;
        next.lifecycle = planned;
        next.is_accepting_ingress = false;
        self.replace_instance(next)?;
        let result = self.host.recover(&checkpoint, logical_tick);
        self.sync_instance(result.is_ok())?;
        result.map_err(Failure::from)
    }

    // r[impl molten.system_extension.native_host.recovery]
    pub fn restart(&mut self, logical_tick: u64) -> std::result::Result<LifecycleReceipt, Failure> {
        if self.host.state().phase != LifecyclePhase::Failed {
            self.observe_process_loss()?;
        }
        self.prepare_restart()?;
        let result = self.host.restart(logical_tick);
        self.sync_instance(result.is_ok())?;
        result.map_err(Failure::from)
    }
}
