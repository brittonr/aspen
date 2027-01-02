use super::*;

impl<P, J> Process<P, J>
where
    P: ExecutionFabricPort,
    J: NativeHostJournal,
{
    fn finish_receipt(
        &mut self,
        operation_ref: &str,
        envelope: &CanonicalCallbackEnvelope,
        receipt_ref: String,
        outcome: (GuestOperationState, RunnerStageState, Option<&'static str>),
    ) -> Result<(), CallbackFailure> {
        let (state, lifecycle, diagnostic_code) = outcome;
        self.complete_callback(CallbackCompletionInput {
            operation_ref,
            envelope_ref: &envelope.envelope_ref,
            invocation: &envelope.invocation,
            state,
            terminal_ref: (state == GuestOperationState::Terminal).then(|| receipt_ref.clone()),
            execution_receipt_ref: Some(receipt_ref),
            lifecycle,
            diagnostic_code,
        })
    }

    pub(super) fn accept_execution_receipt(
        &mut self,
        operation_ref: &str,
        envelope: &CanonicalCallbackEnvelope,
        receipt: Receipt,
    ) -> Result<CallbackOutcome, CallbackFailure> {
        let is_accepted = receipt.process.lifecycle == RunnerStageState::Exited
            && receipt.process.disposition == ObservedDisposition::ExitPolicyAccepted
            && !receipt.process.stdout.truncated;
        if !is_accepted {
            self.finish_receipt(
                operation_ref,
                envelope,
                receipt.receipt_ref,
                (GuestOperationState::Terminal, receipt.process.lifecycle, Some(CALLBACK_DIAGNOSTIC_CODE)),
            )?;
            return Err(CallbackFailure::ProcessObservation(CALLBACK_DIAGNOSTIC_CODE));
        }
        let maximum_values = self.maximum_materialized_values()?;
        let materialized = match decode_callback_outcome(&receipt.process.stdout.retained_bytes, CallbackFrameBounds {
            maximum_bytes: self.template.host_profile.profile.max_callback_output_bytes,
            maximum_value_bytes: self.template.host_profile.profile.max_materialized_value_bytes,
            maximum_items: maximum_values,
        }) {
            Ok(outcome) => outcome,
            Err(error) => {
                self.finish_receipt(
                    operation_ref,
                    envelope,
                    receipt.receipt_ref,
                    (GuestOperationState::Terminal, RunnerStageState::Exited, Some(CALLBACK_WIRE_CODE)),
                )?;
                return Err(CallbackFailure::Wire(error.to_string()));
            }
        };
        let outcome = materialized.project();
        let issues = validate_callback_outcome(
            self.template.admitted.manifest(),
            envelope.invocation.generation,
            envelope.invocation.incarnation,
            &envelope.invocation,
            &outcome,
        );
        if !issues.is_empty() {
            self.finish_receipt(
                operation_ref,
                envelope,
                receipt.receipt_ref,
                (GuestOperationState::Terminal, RunnerStageState::Exited, Some(CALLBACK_WIRE_CODE)),
            )?;
            return Err(CallbackFailure::Admission(format!("callback outcome denied: {issues:?}")));
        }
        if let Err(error) = self.publish_outcome_values(operation_ref, &materialized) {
            return self.record_publish_failure(operation_ref, envelope, receipt.receipt_ref, error);
        }
        self.finish_receipt(
            operation_ref,
            envelope,
            receipt.receipt_ref,
            (GuestOperationState::Terminal, RunnerStageState::Exited, None),
        )?;
        debug_assert!(is_accepted);
        debug_assert!(issues.is_empty());
        Ok(outcome)
    }

    fn record_publish_failure(
        &mut self,
        operation_ref: &str,
        envelope: &CanonicalCallbackEnvelope,
        receipt_ref: String,
        error: CallbackFailure,
    ) -> Result<CallbackOutcome, CallbackFailure> {
        let state = if let CallbackFailure::Value(failure) = &error
            && failure.may_have_published()
        {
            GuestOperationState::Unknown
        } else {
            GuestOperationState::Terminal
        };
        self.finish_receipt(
            operation_ref,
            envelope,
            receipt_ref,
            (state, RunnerStageState::Exited, Some(CALLBACK_VALUE_CODE)),
        )?;
        Err(error)
    }

    fn publish_outcome_values(
        &mut self,
        callback_operation_ref: &str,
        outcome: &MaterializedCallbackOutcome,
    ) -> Result<(), CallbackFailure> {
        let mut values = std::collections::BTreeMap::<String, (String, &GuestCallbackValue)>::new();
        for (position, value) in outcome.outputs.iter().enumerate() {
            let role = format!("output-{position}");
            insert_publication_value(&mut values, role, value)?;
        }
        for (position, effect) in outcome.effects.iter().enumerate() {
            let role = format!("effect-request-{position}");
            insert_publication_value(&mut values, role, &effect.request)?;
        }
        if let Some(state) = &outcome.state {
            insert_publication_value(&mut values, "state".to_string(), state)?;
        }
        if let Some(checkpoint) = &outcome.checkpoint {
            insert_publication_value(&mut values, "checkpoint".to_string(), checkpoint)?;
        }
        let total_values = values.len();
        for (_value_ref, (role, value)) in values {
            self.publish_external_value(ExternalValuePublication {
                parent_ref: callback_operation_ref,
                role: &role,
                value,
            })?;
        }
        debug_assert!(!callback_operation_ref.is_empty());
        debug_assert!(total_values <= outcome.outputs.len().saturating_add(outcome.effects.len()).saturating_add(2));
        Ok(())
    }

    pub(super) fn record_execution_failure(
        &mut self,
        operation_ref: &str,
        envelope: &CanonicalCallbackEnvelope,
        failure: Box<PortFailure>,
    ) -> Result<CallbackOutcome, CallbackFailure> {
        let next_state = if failure.kind == PortFailureKind::RejectedBeforeStart {
            GuestOperationState::Terminal
        } else {
            GuestOperationState::Unknown
        };
        let terminal_ref = failure.receipt.as_ref().map(|receipt| receipt.receipt_ref.clone()).or_else(|| {
            (next_state == GuestOperationState::Terminal)
                .then(|| guest_identity_ref(&["native-callback-prestart-failure-v2", operation_ref]))
        });
        let lifecycle = failure
            .process_observation
            .as_ref()
            .map_or(RunnerStageState::FailedBeforeStart, |process| process.lifecycle);
        self.complete_callback(CallbackCompletionInput {
            operation_ref,
            envelope_ref: &envelope.envelope_ref,
            invocation: &envelope.invocation,
            state: next_state,
            terminal_ref: terminal_ref.clone(),
            execution_receipt_ref: terminal_ref,
            lifecycle,
            diagnostic_code: Some(failure.diagnostic_code),
        })?;
        debug_assert!(!operation_ref.is_empty());
        debug_assert!(!envelope.envelope_ref.is_empty());
        Err(CallbackFailure::Execution(failure))
    }

    pub(super) fn complete_callback(&mut self, input: CallbackCompletionInput<'_>) -> Result<(), CallbackFailure> {
        let CallbackCompletionInput {
            operation_ref,
            envelope_ref,
            invocation,
            state,
            terminal_ref,
            execution_receipt_ref,
            lifecycle,
            diagnostic_code,
        } = input;
        self.observe_operation(operation_ref, state, terminal_ref)?;
        self.observations.push(InvocationObservation {
            envelope_ref: envelope_ref.to_string(),
            operation_ref: operation_ref.to_string(),
            execution_receipt_ref,
            lifecycle,
            diagnostic_code,
        });
        if invocation.generation
            != self.instance.lock().map_err(|_| CallbackFailure::StatePoisoned)?.lifecycle.generation
        {
            return Err(CallbackFailure::Admission(
                "callback completion generation differs from durable instance".to_string(),
            ));
        }
        debug_assert!(!operation_ref.is_empty());
        debug_assert!(!self.observations.is_empty());
        Ok(())
    }

    pub(super) fn observe_operation(
        &self,
        operation_ref: &str,
        state: GuestOperationState,
        terminal_ref: Option<String>,
    ) -> Result<(), CallbackFailure> {
        let current = self.instance.lock().map_err(|_| CallbackFailure::StatePoisoned)?.clone();
        let next = observe_guest_operation(&current, operation_ref, state, terminal_ref)
            .map_err(|issues| CallbackFailure::Admission(format!("native operation observation denied: {issues:?}")))?;
        self.replace_instance(next)
    }

    pub(super) fn replace_instance(&self, instance: GuestInstanceRecord) -> Result<(), CallbackFailure> {
        self.save_instance(&instance)?;
        *self.instance.lock().map_err(|_| CallbackFailure::StatePoisoned)? = instance;
        Ok(())
    }

    pub(super) fn save_instance(&self, instance: &GuestInstanceRecord) -> Result<(), CallbackFailure> {
        self.journal
            .lock()
            .map_err(|_| CallbackFailure::StatePoisoned)?
            .save_instance(instance)
            .map(|_| ())
            .map_err(CallbackFailure::Journal)
    }
}

impl<P, J> SystemExtensionExecutor for Process<P, J>
where
    P: ExecutionFabricPort,
    J: NativeHostJournal,
{
    fn execution_profile(&self) -> ExecutionProfile {
        ExecutionProfile::NativeProcess
    }

    fn failure_class(&self) -> crate::system_extension::FailureClass {
        crate::system_extension::FailureClass::Retryable
    }

    fn invoke(&mut self, invocation: &CallbackInvocation) -> std::result::Result<CallbackOutcome, String> {
        self.invoke_native(invocation).map_err(|error| {
            // The receipt records the code; the bounded detail says why the code was chosen.
            let detail: String = error.detail().chars().take(160).collect();
            format!("{}: {detail}", error.diagnostic_code())
        })
    }

    fn commit_admitted_outcome(
        &mut self,
        invocation: &CallbackInvocation,
        outcome: &CallbackOutcome,
    ) -> std::result::Result<(), String> {
        let Some(state_ref) = &outcome.state_ref else {
            return Ok(());
        };
        let mut next = self.instance.lock().map_err(|_| CALLBACK_LOCK_CODE.to_string())?.clone();
        if next.lifecycle.generation != invocation.generation {
            return Err("native callback semantic state generation mismatch".to_string());
        }
        next.state_ref = Some(state_ref.clone());
        self.replace_instance(next).map_err(|error| error.diagnostic_code().to_string())
    }
}
