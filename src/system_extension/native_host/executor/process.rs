use super::*;

impl<P, J> Process<P, J>
where
    P: ExecutionFabricPort,
    J: NativeHostJournal,
{
    pub fn new(
        port: P,
        journal: std::sync::Arc<std::sync::Mutex<J>>,
        values: SharedCallbackValuePort,
        instance: std::sync::Arc<std::sync::Mutex<GuestInstanceRecord>>,
        template: ExecutionTemplate,
    ) -> Result<Self, CallbackFailure> {
        if template.request.profile_ref != port.profile().profile.descriptor.profile_ref {
            return Err(CallbackFailure::Admission(
                "native executor request profile differs from the selected execution port".to_string(),
            ));
        }
        if template.executable.executable.execution_profile_ref != template.host_profile.profile.execution_profile_ref {
            return Err(CallbackFailure::Admission("native executable and host execution profiles differ".to_string()));
        }
        if template.admitted.manifest_ref() != template.executable.executable.manifest_ref
            || template.admitted.manifest_ref() != template.context.manifest_ref
        {
            return Err(CallbackFailure::Admission(
                "native executor manifest snapshot differs from executable or callback context".to_string(),
            ));
        }
        debug_assert_eq!(template.request.profile_ref, port.profile().profile.descriptor.profile_ref);
        debug_assert_eq!(template.admitted.manifest_ref(), template.context.manifest_ref);
        Ok(Self {
            port,
            journal,
            values,
            instance,
            template,
            cancellation: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            observations: Vec::new(),
        })
    }

    pub fn observations(&self) -> &[InvocationObservation] {
        &self.observations
    }

    pub fn cancellation_handle(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        self.cancellation.clone()
    }

    pub fn journal(&self) -> &std::sync::Arc<std::sync::Mutex<J>> {
        &self.journal
    }

    pub fn values(&self) -> &SharedCallbackValuePort {
        &self.values
    }

    pub fn instance(&self) -> &std::sync::Arc<std::sync::Mutex<GuestInstanceRecord>> {
        &self.instance
    }

    // r[impl molten.system_extension.native_host.value_intent]
    // r[impl molten.system_extension.native_host.value_materialization]
    pub fn invoke_native(&mut self, invocation: &CallbackInvocation) -> Result<CallbackOutcome, CallbackFailure> {
        let context = self.callback_context()?;
        let operation_ref = super::types::callback_operation_ref(&context, invocation);
        self.commit_callback_intent(&operation_ref, invocation)?;
        let inputs = match self.materialize_inputs(&context, invocation) {
            Ok(inputs) => inputs,
            Err(error) => {
                self.complete_callback(CallbackCompletionInput {
                    operation_ref: &operation_ref,
                    envelope_ref: &operation_ref,
                    invocation,
                    state: GuestOperationState::Terminal,
                    terminal_ref: Some(guest_identity_ref(&[
                        "native-callback-materialization-failure-v2",
                        &operation_ref,
                    ])),
                    execution_receipt_ref: None,
                    lifecycle: RunnerStageState::FailedBeforeStart,
                    diagnostic_code: Some(CALLBACK_VALUE_CODE),
                })?;
                return Err(error);
            }
        };
        let envelope = canonical_callback_envelope(&context, invocation, &inputs)
            .map_err(|error| CallbackFailure::Wire(error.to_string()))?;
        let maximum_values = self.maximum_materialized_values()?;
        if let Err(error) = decode_callback_envelope(&envelope.bytes, CallbackFrameBounds {
            maximum_bytes: self.template.host_profile.profile.max_callback_input_bytes,
            maximum_value_bytes: self.template.host_profile.profile.max_materialized_value_bytes,
            maximum_items: maximum_values,
        }) {
            self.complete_callback(CallbackCompletionInput {
                operation_ref: &operation_ref,
                envelope_ref: &envelope.envelope_ref,
                invocation,
                state: GuestOperationState::Terminal,
                terminal_ref: Some(guest_identity_ref(&["native-callback-envelope-denial-v2", &operation_ref])),
                execution_receipt_ref: None,
                lifecycle: RunnerStageState::FailedBeforeStart,
                diagnostic_code: Some(CALLBACK_WIRE_CODE),
            })?;
            return Err(CallbackFailure::Wire(error.to_string()));
        }
        let request = self.execution_request(&operation_ref, &envelope)?;
        let resolved = self.resolved_context(&envelope);
        debug_assert!(!operation_ref.is_empty());
        debug_assert!(!envelope.envelope_ref.is_empty());
        let execution = self.port.execute(&request, &resolved, Some(&self.cancellation));
        match execution {
            Ok(receipt) => self.accept_execution_receipt(&operation_ref, &envelope, receipt),
            Err(failure) => self.record_execution_failure(&operation_ref, &envelope, failure),
        }
    }

    // r[impl molten.system_extension.native_host.value_intent]
    // r[impl molten.system_extension.native_host.value_publication]
    pub fn publish_external_value(
        &mut self,
        publication: ExternalValuePublication<'_>,
    ) -> Result<ValuePublicationReceipt, CallbackFailure> {
        let ExternalValuePublication {
            parent_ref,
            role,
            value,
        } = publication;
        admit_callback_value(value, self.template.host_profile.profile.max_materialized_value_bytes)
            .map_err(CallbackFailure::Value)?;
        let generation = self.instance.lock().map_err(|_| CallbackFailure::StatePoisoned)?.lifecycle.generation;
        let operation_ref = guest_identity_ref(&[
            "native-value-publication-operation-v2",
            parent_ref,
            role,
            &value.value_ref,
            &generation.to_string(),
        ]);
        let operation = GuestOperationRecord {
            schema: NATIVE_OPERATION_SCHEMA.to_string(),
            operation_ref: operation_ref.clone(),
            parent_ref: parent_ref.to_string(),
            kind: GuestOperationKind::ValuePublication,
            generation,
            state: GuestOperationState::IntentCommitted,
            terminal_ref: None,
            is_retry_permitted: false,
        };
        let current = self.instance.lock().map_err(|_| CallbackFailure::StatePoisoned)?.clone();
        let next = commit_guest_operation_intent(&self.template.host_profile, &current, operation)
            .map_err(|issues| CallbackFailure::Admission(format!("value publication intent denied: {issues:?}")))?;
        self.replace_instance(next)?;
        debug_assert!(!operation_ref.is_empty());
        debug_assert!(!value.value_ref.is_empty());
        let publication = self
            .values
            .lock()
            .map_err(|_| CallbackFailure::StatePoisoned)?
            .publish(value, self.template.host_profile.profile.max_materialized_value_bytes);
        match publication {
            Ok(receipt) => {
                let terminal_ref = guest_identity_ref(&[
                    "native-value-publication-observation-v2",
                    &operation_ref,
                    &receipt.publication_ref,
                ]);
                self.observe_operation(&operation_ref, GuestOperationState::Terminal, Some(terminal_ref))?;
                Ok(receipt)
            }
            Err(failure) => {
                let state = if failure.may_have_published() {
                    GuestOperationState::Unknown
                } else {
                    GuestOperationState::Terminal
                };
                let terminal_ref = (!failure.may_have_published())
                    .then(|| guest_identity_ref(&["native-value-publication-rejection-v2", &operation_ref]));
                self.observe_operation(&operation_ref, state, terminal_ref)?;
                Err(CallbackFailure::Value(failure))
            }
        }
    }

    fn callback_context(&self) -> Result<CallbackContext, CallbackFailure> {
        let instance = self.instance.lock().map_err(|_| CallbackFailure::StatePoisoned)?;
        let mut context = self.template.context.clone();
        context.state_ref.clone_from(&instance.state_ref);
        Ok(context)
    }

    pub(super) fn maximum_materialized_values(&self) -> Result<u64, CallbackFailure> {
        u64::try_from(self.template.host_profile.profile.max_materialized_values)
            .map_err(|_| CallbackFailure::Admission("native materialized value count does not fit u64".to_string()))
    }

    fn materialize_inputs(
        &self,
        context: &CallbackContext,
        invocation: &CallbackInvocation,
    ) -> Result<CallbackInputs, CallbackFailure> {
        let mut values = self.values.lock().map_err(|_| CallbackFailure::StatePoisoned)?;
        let maximum = self.template.host_profile.profile.max_materialized_value_bytes;
        let payload = invocation
            .payload_ref
            .as_deref()
            .map(|value_ref| values.materialize(value_ref, maximum))
            .transpose()
            .map_err(CallbackFailure::Value)?;
        let state = context
            .state_ref
            .as_deref()
            .map(|value_ref| values.materialize(value_ref, maximum))
            .transpose()
            .map_err(CallbackFailure::Value)?;
        Ok(CallbackInputs { payload, state })
    }

    fn commit_callback_intent(
        &mut self,
        operation_ref: &str,
        invocation: &CallbackInvocation,
    ) -> Result<(), CallbackFailure> {
        let operation = GuestOperationRecord {
            schema: NATIVE_OPERATION_SCHEMA.to_string(),
            operation_ref: operation_ref.to_string(),
            parent_ref: invocation.event_ref.clone(),
            kind: GuestOperationKind::Callback,
            generation: invocation.generation,
            state: GuestOperationState::IntentCommitted,
            terminal_ref: None,
            is_retry_permitted: false,
        };
        let current = self.instance.lock().map_err(|_| CallbackFailure::StatePoisoned)?.clone();
        let next = commit_guest_operation_intent(&self.template.host_profile, &current, operation)
            .map_err(|issues| CallbackFailure::Admission(format!("callback intent denied: {issues:?}")))?;
        self.replace_instance(next)
    }

    /// Builds the callback execution request and admits it against the service's independently
    /// admitted authority grant and the live supervisor generation.
    ///
    /// The template authority is the grant admitted with the service; it is never rewritten from
    /// the request. Only the host-derived operation identity and the active generation scope it
    /// to this execution, so a stale callback generation or a request whose executable,
    /// workspace, extension, or grant bindings differ from the admitted grant is denied before
    /// any process starts.
    // r[impl molten.system_extension.independent_authority_and_output_gate]
    fn execution_request(
        &self,
        operation_ref: &str,
        envelope: &CanonicalCallbackEnvelope,
    ) -> Result<Request, CallbackFailure> {
        let active_generation =
            self.instance.lock().map_err(|_| CallbackFailure::StatePoisoned)?.lifecycle.generation.get();
        let mut request = self.template.request.clone();
        request.operation_ref = operation_ref.to_string();
        request.idempotency_ref = guest_identity_ref(&[
            "native-callback-idempotency-v2",
            operation_ref,
            &envelope.envelope_ref,
            &self.template.executable.executable.executable_ref,
        ]);
        request.extension_id = envelope.context.extension_id.clone();
        request.service_id = envelope.context.service_id.clone();
        request.callback_ref = envelope.invocation.event_ref.clone();
        request.effect_ref = envelope.envelope_ref.clone();
        request.generation = envelope.invocation.generation.get();
        request.executable_artifact_ref = self.template.executable.executable.executable_ref.clone();
        request.executable_identity_ref = self.template.executable.executable.executable_bytes_ref.clone();
        request.workspace_ref = self.template.resolved.workspace_ref.clone();
        request.stdin_ref = Some(envelope.envelope_ref.clone());
        request.authority_ref = self.template.executable.executable.authority_ref.clone();
        request.resource_grant_ref = self.template.executable.executable.resource_ref.clone();

        let mut authority = self.template.authority.clone();
        authority.operation_ref = operation_ref.to_string();
        authority.generation = active_generation;
        let admitted =
            admit_request(self.port.profile(), &request, &authority, self.template.resources, active_generation)
                .map_err(|error| CallbackFailure::Admission(error.to_string()))?;
        debug_assert!(!operation_ref.is_empty());
        debug_assert!(active_generation >= 1);
        Ok(admitted)
    }

    fn resolved_context(&self, envelope: &CanonicalCallbackEnvelope) -> ResolvedContext {
        let mut resolved = self.template.resolved.clone();
        resolved.executable_artifact_ref = self.template.executable.executable.executable_ref.clone();
        resolved.executable_identity_ref = self.template.executable.executable.executable_bytes_ref.clone();
        resolved.stdin_ref = Some(envelope.envelope_ref.clone());
        resolved.stdin_bytes = Some(envelope.bytes.clone());
        resolved
    }
}
