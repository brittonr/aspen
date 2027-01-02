use super::*;

pub(super) fn run_entropy_conformance(
    profile: &super::AdmittedTimeProfile,
    generation: u64,
) -> molten_node_host::error::Result<bool> {
    let (mode, seed) = match profile.kind {
        super::TimeProfileKind::Live => (super::EntropyMode::ProductionCryptographic, None),
        super::TimeProfileKind::DeterministicSimulation => (super::EntropyMode::DeterministicSimulation, Some(1)),
    };
    let stream = super::open_entropy_stream(profile, generation, &super::EntropyStreamRequest {
        profile_ref: profile.profile_ref.clone(),
        stream_id: "adapter-conformance-stream".to_string(),
        purpose: "adapter-conformance-bound".to_string(),
        capability_ref: CONFORMANCE_CAPABILITY_REF.to_string(),
        generation,
        mode,
        explicit_simulation_seed: seed,
        explicit_simulation_seed_ref: seed.map(|_| CONFORMANCE_CAPABILITY_REF.to_string()),
    })
    .map_err(|error| core_error("open conformance entropy stream", error))?;
    let over_bound_bytes = profile
        .max_entropy_request_bytes
        .checked_add(1)
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("conformance entropy bound overflow"))?;
    let request = super::EntropyRequest::Bytes {
        count: over_bound_bytes,
    };
    debug_assert_eq!(stream.profile_ref, profile.profile_ref);
    debug_assert!(over_bound_bytes > profile.max_entropy_request_bytes);
    let is_rejected = match mode {
        super::EntropyMode::DeterministicSimulation => matches!(
            super::draw_deterministic_entropy(profile, generation, &stream, request),
            Err(super::EntropyError::RequestLimitExceeded { .. })
        ),
        super::EntropyMode::ProductionCryptographic => matches!(
            super::consume_production_entropy(profile, generation, &stream, request, Vec::new()),
            Err(super::EntropyError::RequestLimitExceeded { .. })
        ),
    };
    Ok(is_rejected)
}

#[derive(Debug, Default)]
pub struct OperatingSystemEntropySource;

impl CryptographicEntropySource for OperatingSystemEntropySource {
    fn source_id(&self) -> &'static str {
        "unix-dev-urandom"
    }

    fn fill_secret(&mut self, output: &mut [u8]) -> molten_transport_fabric::fabric::BoundaryResult<()> {
        #[cfg(unix)]
        {
            let mut source = std::fs::File::open(OS_ENTROPY_PATH).map_err(|error| {
                molten_transport_fabric::fabric::BoundaryError::capability(format!(
                    "open production entropy source: {error}"
                ))
            })?;
            source.read_exact(output).map_err(|error| {
                molten_transport_fabric::fabric::BoundaryError::capability(format!(
                    "read production entropy source: {error}"
                ))
            })
        }
        #[cfg(not(unix))]
        {
            let _ = output;
            Err(molten_transport_fabric::fabric::BoundaryError::capability(
                "production entropy adapter has no admitted source on this platform",
            ))
        }
    }
}

pub struct ProductionEntropyAdapter<S: CryptographicEntropySource> {
    source: S,
}

impl<S: CryptographicEntropySource> ProductionEntropyAdapter<S> {
    pub const fn new(source: S) -> Self {
        Self { source }
    }

    pub fn source_id(&self) -> &'static str {
        self.source.source_id()
    }

    pub fn draw(
        &mut self,
        profile: &super::AdmittedTimeProfile,
        active_generation: u64,
        state: &super::EntropyStreamState,
        request: super::EntropyRequest,
    ) -> molten_node_host::error::Result<(super::EntropyTransition, super::EntropyEvidenceMetadata)> {
        let output_len = usize::try_from(request.requested_bytes())
            .map_err(|_| molten_node_host::error::Failure::invalid_harness("entropy request length overflow"))?;
        let mut secret = vec![0; output_len];
        self.source.fill_secret(&mut secret)?;
        let transition = super::consume_production_entropy(profile, active_generation, state, request, secret)
            .map_err(|error| core_error("consume production entropy", error))?;
        let metadata = super::entropy_evidence_metadata(state, &transition);
        Ok((transition, metadata))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fault {
    BackwardWallJump { ticks: u64 },
    ForwardWallJump { ticks: u64 },
    DelayTimer { key: super::TimerKey, ticks: u64 },
    DropTimerDelivery { key: super::TimerKey },
    SaturateSchedulerQueue,
    CancelTimer { key: super::TimerKey },
    PartitionWindow { until_ticks: u64 },
}

pub fn apply_clock_fault(clock: &mut VirtualClockAdapter, fault: &Fault) -> molten_node_host::error::Result<bool> {
    match fault {
        Fault::BackwardWallJump { ticks } => {
            clock.inject_wall_jump(-i128::from(*ticks))?;
            Ok(true)
        }
        Fault::ForwardWallJump { ticks } => {
            clock.inject_wall_jump(i128::from(*ticks))?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

pub fn validate_scheduler_fault_outcome(
    fault: &Fault,
    transition: &super::SchedulerTransition,
) -> molten_node_host::error::Result<()> {
    if matches!(fault, Fault::SaturateSchedulerQueue)
        && !matches!(transition.action, super::SchedulerAction::RejectedOverload | super::SchedulerAction::Backpressure)
    {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "scheduler saturation fault did not produce an explicit overload outcome",
        ));
    }
    Ok(())
}

pub fn poll_timer_with_fault(
    state: &super::TimerState,
    mut poll: molten_core::fabric_time::TimerPollInput,
    fault: Option<&Fault>,
) -> molten_node_host::error::Result<super::TimerTransition> {
    let mut faulted = state.clone();
    if let Some(fault) = fault {
        match fault {
            Fault::DelayTimer { key, ticks } if key == &state.key => {
                faulted.next_deadline_ticks = faulted.next_deadline_ticks.checked_add(*ticks).ok_or_else(|| {
                    molten_node_host::error::Failure::invalid_harness("faulted timer deadline overflow")
                })?;
            }
            Fault::DropTimerDelivery { key } if key == &state.key => {
                faulted.overload = super::TimerOverloadPolicy::DropDue;
                poll.delivery_slots = 0;
            }
            Fault::CancelTimer { key } if key == &state.key => {
                return super::cancel_timer(&faulted, poll.active_generation)
                    .map_err(|error| core_error("cancel faulted timer", error));
            }
            _ => {}
        }
    }
    debug_assert_eq!(faulted.key, state.key);
    debug_assert_eq!(faulted.profile_ref, state.profile_ref);
    super::poll_timer(&faulted, poll).map_err(|error| core_error("poll faulted timer", error))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FaultedDeadlineDecision {
    Evaluated(super::DeadlineDecision),
    PartitionIndeterminate { until_ticks: u64, observed_ticks: u64 },
}

pub fn evaluate_deadline_with_fault(
    profile: &super::AdmittedTimeProfile,
    active_generation: u64,
    deadline: &super::Deadline,
    observed: &super::TimeValue,
    fault: Option<&Fault>,
) -> molten_node_host::error::Result<FaultedDeadlineDecision> {
    if let Some(Fault::PartitionWindow { until_ticks }) = fault
        && observed.ticks() <= *until_ticks
    {
        return Ok(FaultedDeadlineDecision::PartitionIndeterminate {
            until_ticks: *until_ticks,
            observed_ticks: observed.ticks(),
        });
    }
    super::evaluate_deadline(profile, active_generation, deadline, observed)
        .map(FaultedDeadlineDecision::Evaluated)
        .map_err(|error| core_error("evaluate faulted deadline", error))
}

#[derive(Clone, Copy)]
pub(super) struct TimerRequestInput<'a> {
    pub(super) profile: &'a super::AdmittedTimeProfile,
    pub(super) service_id: &'a str,
    pub(super) generation: u64,
    pub(super) domain: super::TimeDomain,
    pub(super) deadline_ticks: u64,
    pub(super) sequence: u64,
}

pub(super) fn conformance_timer_request(input: TimerRequestInput<'_>) -> super::TimerScheduleRequest {
    let TimerRequestInput {
        profile,
        service_id,
        generation,
        domain,
        deadline_ticks,
        sequence,
    } = input;
    debug_assert!(!profile.profile_ref.is_empty());
    debug_assert!(!service_id.is_empty());
    super::TimerScheduleRequest {
        profile_ref: profile.profile_ref.clone(),
        key: super::TimerKey {
            service_id: service_id.to_string(),
            generation,
            sequence,
        },
        domain,
        deadline_ticks,
        kind: super::TimerKind::OneShot,
        ordering_key: sequence,
        coalescing: super::TimerCoalescingPolicy::CoalesceLatest,
        lateness: super::TimerLatenessPolicy::DeliverRegardless,
        overload: super::TimerOverloadPolicy::RejectAndRetain,
        resource_charge: super::TimerResourceCharge::single_slot(),
    }
}

pub(super) fn duration_to_u64_nanos(duration: std::time::Duration) -> molten_node_host::error::Result<u64> {
    let seconds = duration
        .as_secs()
        .checked_mul(NANOS_PER_SECOND)
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("duration seconds overflow"))?;
    seconds
        .checked_add(u64::from(duration.subsec_nanos()))
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("duration nanoseconds overflow"))
}

pub(super) fn core_error(label: &str, error: impl std::fmt::Debug) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("{label}: {error:?}"))
}
