//! Async hostcall adapter with independently operated deadline and cancellation ownership,
//! reservation-before-effect persistence, outcome-before-replay persistence, and permanent
//! session poisoning on post-reservation failure.
// r[impl molten.wasm_component.admitted_fabric_effect_world]
// r[impl molten.system_extension.fabric_component_execution]

/// Independent cancellation handle shared between the host supervisor and active host futures.
#[derive(Clone)]
pub struct CancellationOwner {
    sender: std::sync::Arc<tokio::sync::watch::Sender<bool>>,
}

impl Default for CancellationOwner {
    fn default() -> Self {
        Self::new()
    }
}

impl CancellationOwner {
    pub fn new() -> Self {
        let (sender, _receiver) = tokio::sync::watch::channel(false);
        Self {
            sender: std::sync::Arc::new(sender),
        }
    }

    pub fn cancel(&self) {
        let _previous = self.sender.send_replace(true);
    }

    pub fn is_cancelled(&self) -> bool {
        *self.sender.borrow()
    }

    pub(crate) fn subscribe(&self) -> tokio::sync::watch::Receiver<bool> {
        self.sender.subscribe()
    }
}

/// Hostcall invocation request presented to `HostSession`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostcallRequest {
    pub fence: molten_wasm_policy_core::fabric::session::Fence,
    pub sequence: u64,
    pub operation: molten_wasm_policy_core::fabric::Operation,
    pub resource: String,
    pub request_bytes: Vec<u8>,
    pub declared_request_ref: String,
    pub fuel_cost_units: u64,
    pub requested_timeout_ms: u64,
}

/// Terminal or uncertain hostcall result returned after durable log persistence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostcallOutcome {
    Completed {
        entry: molten_wasm_policy_core::fabric::session::RecordedEffectEntry,
        response_bytes: Vec<u8>,
    },
    Uncertain {
        entry: molten_wasm_policy_core::fabric::session::RecordedEffectEntry,
    },
}

/// Configuration bundle for constructing a live `HostSession`.
pub struct SessionConfig {
    pub active_fence: molten_wasm_policy_core::fabric::session::Fence,
    pub budget: molten_wasm_policy_core::fabric::budget::Ledger,
    pub capabilities: molten_wasm_policy_core::fabric::capabilities::Matrix,
    pub effect_log: std::sync::Arc<dyn super::ports::EffectLogPort>,
    pub host_port: std::sync::Arc<dyn super::ports::FabricHostPort>,
    pub cancellation: CancellationOwner,
}

/// Live `molten.wasm.component.fabric.v1` hostcall session enforcing pure policy admission,
/// reservation-before-effect, independent host-future cancellation, and permanent poisoning.
pub struct HostSession {
    policy: molten_wasm_policy_core::fabric::session::Policy,
    effect_log: std::sync::Arc<dyn super::ports::EffectLogPort>,
    host_port: std::sync::Arc<dyn super::ports::FabricHostPort>,
    cancellation: CancellationOwner,
}

impl HostSession {
    pub fn new(config: SessionConfig) -> Self {
        Self {
            policy: molten_wasm_policy_core::fabric::session::Policy::new(
                config.active_fence,
                config.budget,
                config.capabilities,
            ),
            effect_log: config.effect_log,
            host_port: config.host_port,
            cancellation: config.cancellation,
        }
    }

    pub const fn policy(&self) -> &molten_wasm_policy_core::fabric::session::Policy {
        &self.policy
    }

    pub const fn is_poisoned(&self) -> bool {
        self.policy.is_poisoned()
    }

    pub fn cancellation_owner(&self) -> CancellationOwner {
        self.cancellation.clone()
    }

    /// Evaluates pre-effect admission, persists the reservation before invoking any shell port,
    /// executes the host future under an independent deadline + cancellation owner, and persists
    /// the terminal or `Uncertain` outcome before returning.
    pub async fn invoke(
        &mut self,
        request: &HostcallRequest,
    ) -> molten_wasm_policy_core::fabric::Result<HostcallOutcome> {
        let admission = molten_wasm_policy_core::fabric::session::AdmissionRequest {
            fence: request.fence,
            sequence: request.sequence,
            operation: request.operation,
            resource: &request.resource,
            request_bytes: &request.request_bytes,
            declared_request_ref: &request.declared_request_ref,
            fuel_cost: request.fuel_cost_units,
            requested_timeout_ms: request.requested_timeout_ms,
        };
        let token = self.policy.admit_and_reserve(&admission)?;
        let reservation = super::ports::PersistedReservation {
            fence: token.fence,
            sequence: token.sequence,
            operation: token.operation,
            resource: request.resource.clone(),
            request_ref: token.request_ref.clone(),
            request_bytes: request.request_bytes.clone(),
            effective_timeout_ms: token.effective_timeout_ms,
        };
        if self.effect_log.persist_reservation(&reservation).is_err() {
            return self.poison_and_record(
                token,
                &request.request_bytes,
                molten_wasm_policy_core::fabric::session::PoisonReason::OutcomePersistenceFailure,
            );
        }
        let dispatch = super::ports::HostDispatch {
            fence: token.fence,
            sequence: token.sequence,
            operation: token.operation,
            resource: request.resource.clone(),
            request_ref: token.request_ref.clone(),
            request_bytes: request.request_bytes.clone(),
        };
        let host_result = self.await_bounded_host_future(dispatch, token.effective_timeout_ms).await;
        self.finalize_host_result(token, &request.request_bytes, host_result)
    }

    async fn await_bounded_host_future(
        &self,
        dispatch: super::ports::HostDispatch,
        timeout_ms: u64,
    ) -> Result<Result<Vec<u8>, super::ports::HostPortError>, tokio::time::error::Elapsed> {
        let deadline = std::time::Duration::from_millis(timeout_ms);
        let mut cancel_rx = self.cancellation.subscribe();
        let is_already_cancelled = *cancel_rx.borrow();
        tokio::time::timeout(deadline, async {
            if is_already_cancelled {
                return Err(super::ports::HostPortError::Cancelled);
            }
            tokio::select! {
                biased;
                signal = cancel_rx.changed() => match signal {
                    Ok(()) | Err(_) => Err(super::ports::HostPortError::Cancelled),
                },
                output = self.host_port.execute(dispatch) => output,
            }
        })
        .await
    }

    fn finalize_host_result(
        &mut self,
        token: molten_wasm_policy_core::fabric::session::ReservationToken,
        request_bytes: &[u8],
        host_result: Result<Result<Vec<u8>, super::ports::HostPortError>, tokio::time::error::Elapsed>,
    ) -> molten_wasm_policy_core::fabric::Result<HostcallOutcome> {
        let response_bytes = match host_result {
            Err(_elapsed) => {
                return self.poison_and_record(
                    token,
                    request_bytes,
                    molten_wasm_policy_core::fabric::session::PoisonReason::HostFutureDeadlineExceeded,
                );
            }
            Ok(Err(super::ports::HostPortError::LostResultAfterSubmission { detail: _ })) => {
                return self.poison_and_record(
                    token,
                    request_bytes,
                    molten_wasm_policy_core::fabric::session::PoisonReason::LostResultAfterSubmission,
                );
            }
            Ok(Err(
                super::ports::HostPortError::Cancelled
                | super::ports::HostPortError::ExecutionFault { detail: _ }
                | super::ports::HostPortError::PersistenceFault { detail: _ },
            )) => {
                return self.poison_and_record(
                    token,
                    request_bytes,
                    molten_wasm_policy_core::fabric::session::PoisonReason::PostReservationHostFailure,
                );
            }
            Ok(Ok(bytes)) => bytes,
        };
        self.commit_response(token, request_bytes, response_bytes)
    }

    fn commit_response(
        &mut self,
        token: molten_wasm_policy_core::fabric::session::ReservationToken,
        request_bytes: &[u8],
        response_bytes: Vec<u8>,
    ) -> molten_wasm_policy_core::fabric::Result<HostcallOutcome> {
        let limits = self.policy.budget().limits();
        let response_len_bytes = u64::try_from(response_bytes.len()).map_err(|_| {
            molten_wasm_policy_core::fabric::Denial::new(
                molten_wasm_policy_core::fabric::DenialClass::HostcallByteBudgetExceeded,
                "response byte length overflow",
            )
        })?;
        let response_ref = match molten_wasm_policy_core::fabric::session::replay::validate_canonical_output(
            &response_bytes,
            limits.max_single_hostcall_bytes,
        ) {
            Ok(reference) => reference,
            Err(denial) => {
                let _uncertain = self.poison_and_record(
                    token,
                    request_bytes,
                    molten_wasm_policy_core::fabric::session::PoisonReason::NonCanonicalHostResponse,
                )?;
                return Err(denial);
            }
        };
        let is_within_cumulative = self
            .policy
            .budget()
            .cumulative_hostcall_bytes()
            .checked_add(response_len_bytes)
            .is_some_and(|total_bytes| total_bytes <= limits.max_cumulative_hostcall_bytes);
        if !is_within_cumulative {
            let _uncertain = self.poison_and_record(
                token,
                request_bytes,
                molten_wasm_policy_core::fabric::session::PoisonReason::PostReservationHostFailure,
            )?;
            return Err(molten_wasm_policy_core::fabric::Denial::new(
                molten_wasm_policy_core::fabric::DenialClass::HostcallByteBudgetExceeded,
                "host response exceeds cumulative turn byte ceiling",
            ));
        }
        let provisional_entry = molten_wasm_policy_core::fabric::session::RecordedEffectEntry {
            fence: token.fence,
            sequence: token.sequence,
            operation: token.operation,
            request_ref: token.request_ref.clone(),
            outcome: molten_wasm_policy_core::fabric::session::HostcallOutcome::Completed { response_ref },
        };
        if self.effect_log.persist_outcome(&provisional_entry, request_bytes, Some(&response_bytes)).is_err() {
            return self.poison_and_record(
                token,
                request_bytes,
                molten_wasm_policy_core::fabric::session::PoisonReason::OutcomePersistenceFailure,
            );
        }
        let committed_entry = self.policy.record_terminal_response(token, &response_bytes)?;
        Ok(HostcallOutcome::Completed {
            entry: committed_entry,
            response_bytes,
        })
    }

    fn poison_and_record(
        &mut self,
        token: molten_wasm_policy_core::fabric::session::ReservationToken,
        request_bytes: &[u8],
        reason: molten_wasm_policy_core::fabric::session::PoisonReason,
    ) -> molten_wasm_policy_core::fabric::Result<HostcallOutcome> {
        let entry = self.policy.poison_after_reservation(token, reason)?;
        match self.effect_log.persist_outcome(&entry, request_bytes, None) {
            Ok(()) | Err(_) => {}
        }
        Ok(HostcallOutcome::Uncertain { entry })
    }
}
