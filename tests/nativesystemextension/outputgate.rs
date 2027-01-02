use molten::system_extension::*;

use crate::support::*;

#[derive(Clone, Copy)]
#[octet::sealed_enum]
enum InvalidEffectOutput {
    Missing,
    IdentityMismatch,
    Oversized,
}

struct InvalidEffectPort {
    kind: InvalidEffectOutput,
    routed: u64,
}

impl FabricEffectPort for InvalidEffectPort {
    fn route(
        &mut self,
        _binding: &molten::fabric::CanonicalPortBinding,
        _effect: &TypedEffectRequest,
    ) -> molten::fabric::BoundaryResult<PortEffectOutput> {
        self.routed = self
            .routed
            .checked_add(1)
            .ok_or_else(|| molten::fabric::BoundaryError::malformed("invalid effect route count overflow"))?;
        let (output_ref, materialized_output) = match self.kind {
            InvalidEffectOutput::Missing => (HASH_E.to_string(), None),
            InvalidEffectOutput::IdentityMismatch => (
                HASH_E.to_string(),
                Some(GuestCallbackValue {
                    value_ref: HASH_E.to_string(),
                    bytes: b"identity-mismatch".to_vec(),
                }),
            ),
            InvalidEffectOutput::Oversized => {
                let bytes = vec![0; OVERSIZED_VALUE_BYTES];
                let value_ref = molten::codec::content_ref_from_bytes(&bytes);
                (value_ref.clone(), Some(GuestCallbackValue { value_ref, bytes }))
            }
        };
        debug_assert!(self.routed > 0);
        debug_assert!(!output_ref.is_empty());
        Ok(PortEffectOutput {
            output_schema_ref: effect_output_schema(),
            output_ref,
            materialized_output,
        })
    }
}

// r[verify molten.system_extension.independent_authority_and_output_gate]
// r[verify molten.system_extension.native_host.effect_completion_value.rejected]
#[test]
fn materializing_native_host_rejects_missing_mismatched_and_oversized_effect_values_without_retry() -> TestResult<()> {
    assert_eq!(u64::try_from(MAX_VALUE_BYTES_USIZE), Ok(MAX_VALUE_BYTES));
    for kind in [
        InvalidEffectOutput::Missing,
        InvalidEffectOutput::IdentityMismatch,
        InvalidEffectOutput::Oversized,
    ] {
        let cohort = Cohort::new()?;
        let mut service = cohort.install()?;
        service.start(START_TICK).or_fail("start native service")?;
        let accepted = {
            let mut client = Client::new(&mut service);
            client
                .submit(&ingress(GENERATION, cohort.admitted.manifest_ref())?, REQUEST_TICK)
                .or_fail("accepted native ingress")?
        };
        let (callback_receipt, _outcome) =
            accepted.dispatch.require_executed("accepted ingress").or_fail("accepted ingress callback")?;
        let callback_observations = service.host().executor().observations().len();
        let mut effects = InvalidEffectPort { kind, routed: 0 };

        assert!(service.route_effects(&callback_receipt, &mut effects).is_err());
        assert_eq!(effects.routed, 1);
        assert_eq!(service.host().executor().observations().len(), callback_observations);
        let instance = service.instance().or_fail("invalid effect instance")?;
        assert!(!instance.completed_operations.iter().any(|operation| operation.kind == GuestOperationKind::Effect));
        assert!(instance.unresolved.iter().any(|operation| {
            operation.kind == GuestOperationKind::Effect
                && operation.state == GuestOperationState::Unknown
                && operation.terminal_ref.is_none()
                && !operation.is_retry_permitted
        }));
    }
    Ok(())
}

/// Lock ordering: `failure` is acquired and released before `inner`; never held simultaneously.
#[derive(Clone, Default)]
pub(crate) struct ControlledValuePort {
    inner: std::sync::Arc<std::sync::Mutex<InMemoryCallbackValuePort>>,
    failure: std::sync::Arc<std::sync::Mutex<Option<(usize, ValuePortFailureKind)>>>,
}

impl ControlledValuePort {
    pub(crate) fn fail_next(&self, kind: ValuePortFailureKind) -> TestResult<()> {
        self.fail_after(0, kind)
    }

    pub(crate) fn fail_after(&self, successful_publications: usize, kind: ValuePortFailureKind) -> TestResult<()> {
        *self.failure.lock().or_fail("controlled value failure")? = Some((successful_publications, kind));
        Ok(())
    }
}

impl NativeCallbackValuePort for ControlledValuePort {
    fn materialize(
        &mut self,
        value_ref: &str,
        maximum_bytes: u64,
    ) -> std::result::Result<GuestCallbackValue, ValuePortFailure> {
        self.inner
            .lock()
            .map_err(|_| {
                ValuePortFailure::new(
                    ValuePortFailureKind::RejectedBeforeAcceptance,
                    "controlled value port lock is unavailable",
                )
            })?
            .materialize(value_ref, maximum_bytes)
    }

    fn publish(
        &mut self,
        value: &GuestCallbackValue,
        maximum_bytes: u64,
    ) -> std::result::Result<ValuePublicationReceipt, ValuePortFailure> {
        let failure = {
            let mut failure = self.failure.lock().map_err(|_| {
                ValuePortFailure::new(
                    ValuePortFailureKind::RejectedBeforeAcceptance,
                    "controlled value failure lock is unavailable",
                )
            })?;
            match *failure {
                Some((0, kind)) => {
                    *failure = None;
                    Some(kind)
                }
                Some((remaining, kind)) => {
                    *failure = Some((remaining.saturating_sub(1), kind));
                    None
                }
                None => None,
            }
        };
        let mut inner = self.inner.lock().map_err(|_| {
            ValuePortFailure::new(
                ValuePortFailureKind::RejectedBeforeAcceptance,
                "controlled value port lock is unavailable",
            )
        })?;
        if let Some(kind) = failure {
            inner.fail_next_publication(kind);
        }
        debug_assert!(!value.value_ref.is_empty());
        debug_assert!(maximum_bytes > 0);
        inner.publish(value, maximum_bytes)
    }
}

// r[verify molten.system_extension.native_host.execution]
// r[verify molten.system_extension.native_host.validation]
#[test]
fn native_executor_fails_closed_for_malformed_nonzero_timeout_flood_spawn_and_cancellation() -> TestResult<()> {
    let shell = std::path::PathBuf::from("/bin/sh");
    for (script, timeout_ms, output_bytes) in [
        ("printf 'malformed'", NORMAL_TIMEOUT_MS, FULL_OUTPUT_BYTES),
        ("exit 7", NORMAL_TIMEOUT_MS, FULL_OUTPUT_BYTES),
        ("while :; do :; done", SHORT_TIMEOUT_MS, FULL_OUTPUT_BYTES),
        ("printf 'output-flood'", NORMAL_TIMEOUT_MS, SMALL_OUTPUT_BYTES),
    ] {
        let mut cohort = Cohort::new()?;
        cohort.replace_program(ProgramSpec {
            path: shell.clone(),
            arguments: vec!["-c".to_string(), script.to_string()],
            timeout_ms,
            stdout_max_bytes: output_bytes,
        });
        let mut service = cohort.install()?;
        assert!(service.start(START_TICK).is_err());
        assert!(!service.host().executor().observations().is_empty());
    }

    let mut missing = Cohort::new()?;
    missing.replace_program(ProgramSpec {
        path: std::path::PathBuf::from("/definitely/missing/native-extension"),
        arguments: Vec::new(),
        timeout_ms: NORMAL_TIMEOUT_MS,
        stdout_max_bytes: FULL_OUTPUT_BYTES,
    });
    let mut missing_service = missing.install()?;
    assert!(missing_service.start(START_TICK).is_err());

    let cancellation = Cohort::new()?;
    let mut cancelled_service = cancellation.install()?;
    cancelled_service
        .host()
        .executor()
        .cancellation_handle()
        .store(true, std::sync::atomic::Ordering::Release);
    assert!(cancelled_service.start(START_TICK).is_err());
    assert_eq!(
        cancelled_service.host().executor().observations()[0].lifecycle,
        molten::fabric_execution::RunnerStageState::Cancelled
    );
    Ok(())
}
