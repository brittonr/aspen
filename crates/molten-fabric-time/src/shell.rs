//! Application shell for system-extension time, scheduling, and entropy admission.

use super::*;

mod helpers;
mod owned;
mod reservation;

pub use owned::SchedulerChoice;
pub use owned::SchedulerRuntime;
pub use owned::SchedulerRuntimeError;
pub use reservation::*;

use self::helpers::*;

// r[impl molten.modularity.fabric_boundary.shell]

/// Resource limits reported by a hosting system-extension dispatcher for [`TimeHostDescriptor`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchedulerHostLimits {
    pub max_timers: u64,
    pub max_runnables: u64,
    pub max_concurrency: u64,
    pub max_entropy_request_bytes: u64,
}

/// Read-only view of a hosting system-extension dispatcher required to construct an
/// [`ExtensionClockContext`].
pub trait TimeHostDescriptor {
    fn service_id(&self) -> &str;
    fn generation(&self) -> u64;
    fn limits(&self) -> SchedulerHostLimits;
    fn capability_refs(&self) -> &[String];
    fn bound_port_profile(&self, key: &molten_transport_fabric::fabric::FabricPortKey) -> Option<String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionClockContext {
    service_id: String,
    generation: u64,
    max_timers: u64,
    max_runnables: u64,
    max_concurrency: u64,
    max_entropy_request_bytes: u64,
    capability_refs: Vec<String>,
    timer_profile: Option<String>,
    scheduler_profile: Option<String>,
    entropy_profile: Option<String>,
}

impl ExtensionClockContext {
    /// Application-owned admitted service, without an extension manifest envelope.
    /// System extensions must use `from_host` instead.
    pub fn for_application(service_id: String, generation: u64, profile: &AdmittedTimeProfile) -> Self {
        Self {
            service_id,
            generation,
            max_timers: profile.max_timers,
            max_runnables: profile.max_runnables,
            max_concurrency: profile.max_scheduler_concurrency,
            max_entropy_request_bytes: profile.max_entropy_request_bytes,
            capability_refs: Vec::new(),
            timer_profile: Some(profile.profile_id.clone()),
            scheduler_profile: Some(profile.profile_id.clone()),
            entropy_profile: None,
        }
    }

    pub fn from_host<H: TimeHostDescriptor>(host: &H) -> Self {
        let limits = host.limits();
        Self {
            service_id: host.service_id().to_string(),
            generation: host.generation(),
            max_timers: limits.max_timers,
            max_runnables: limits.max_runnables,
            max_concurrency: limits.max_concurrency,
            max_entropy_request_bytes: limits.max_entropy_request_bytes,
            capability_refs: host.capability_refs().to_vec(),
            timer_profile: bound_port_profile(host, FABRIC_TIMER_PORT_ID),
            scheduler_profile: bound_port_profile(host, FABRIC_SCHEDULER_PORT_ID),
            entropy_profile: bound_port_profile(host, FABRIC_ENTROPY_PORT_ID),
        }
    }

    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn from_test_snapshot(
        service_id: &str,
        generation: u64,
        profile: &AdmittedTimeProfile,
        capability_refs: Vec<String>,
    ) -> Self {
        Self {
            service_id: service_id.to_string(),
            generation,
            max_timers: profile.max_timers,
            max_runnables: profile.max_runnables,
            max_concurrency: profile.max_scheduler_concurrency,
            max_entropy_request_bytes: profile.max_entropy_request_bytes,
            capability_refs,
            timer_profile: Some(profile.profile_id.clone()),
            scheduler_profile: Some(profile.profile_id.clone()),
            entropy_profile: Some(profile.profile_id.clone()),
        }
    }

    // r[impl molten.fabric_time.live_sim_parity]
    pub fn schedule_timer(
        &self,
        profile: &AdmittedTimeProfile,
        active_timer_count: u64,
        request: &TimerScheduleRequest,
    ) -> molten_node_host::error::Result<TimerState> {
        ensure_bound_profile(&self.timer_profile, profile, "timer")?;
        if request.key.service_id != self.service_id {
            return Err(molten_node_host::error::Failure::invalid_harness("timer service identity mismatch"));
        }
        if active_timer_count >= self.max_timers {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "system-extension timer limit {} exhausted",
                self.max_timers
            )));
        }
        debug_assert_eq!(request.key.service_id, self.service_id);
        debug_assert!(active_timer_count < self.max_timers);
        super::schedule_timer(
            profile,
            molten_core::fabric_time::TimerScheduleContext {
                active_generation: self.generation,
                active_timer_slots: active_timer_count,
            },
            request,
        )
        .map_err(|error| core_error("system-extension timer admission", error))
    }

    pub fn apply_scheduler_command(
        &self,
        profile: &AdmittedTimeProfile,
        policy: SchedulerPolicy,
        state: &SchedulerState,
        command: &SchedulerCommand,
    ) -> molten_node_host::error::Result<SchedulerTransition> {
        let decision = self
            .preview_command(profile, policy, state, command)
            .map_err(molten_node_host::error::Failure::from)?;
        let mut next = state.clone();
        let action = decision.apply(&mut next, command.clone());
        Ok(SchedulerTransition {
            next,
            action,
            runnable: scheduler_command_key(command).clone(),
        })
    }

    pub fn choose_runnable(
        &self,
        profile: &AdmittedTimeProfile,
        policy: SchedulerPolicy,
        state: &SchedulerState,
        recorded_choice: Option<&RunnableKey>,
    ) -> molten_node_host::error::Result<SchedulerSelection> {
        let decision = self
            .preview_choice(profile, policy, state, recorded_choice, None)
            .map_err(molten_node_host::error::Failure::from)?;
        let selected = state.runnables[decision.index]
            .as_ref()
            .ok_or(SchedulerRuntimeError::Core(SchedulerError::NoReadyRunnable))
            .map_err(molten_node_host::error::Failure::from)?
            .key
            .clone();
        let choice_sequence = decision.choice_sequence;
        let eligible_count = decision.eligible_count;
        let mut next = state.clone();
        decision.apply(&mut next);
        debug_assert_eq!(next.choice_sequence, choice_sequence);
        debug_assert!(eligible_count > 0);
        Ok(SchedulerSelection {
            next,
            selected,
            choice_sequence,
            eligible_count,
        })
    }

    fn preview_command(
        &self,
        profile: &AdmittedTimeProfile,
        policy: SchedulerPolicy,
        state: &SchedulerState,
        command: &SchedulerCommand,
    ) -> std::result::Result<SchedulerCommandDecision, SchedulerRuntimeError> {
        ensure_bound_profile(&self.scheduler_profile, profile, "scheduler")
            .map_err(SchedulerRuntimeError::Admission)?;
        if scheduler_command_key(command).service_id != self.service_id {
            return Err(SchedulerRuntimeError::Admission(molten_node_host::error::Failure::invalid_harness(
                "runnable service identity mismatch",
            )));
        }
        let decision = preview_scheduler_command(profile, policy, state, self.generation, command)
            .map_err(SchedulerRuntimeError::Core)?;
        if decision.usage_change(state).0 > 0 {
            let active = state
                .runnables
                .iter()
                .flatten()
                .filter(|runnable| {
                    matches!(runnable.phase, RunnablePhase::Ready | RunnablePhase::Running | RunnablePhase::Blocked)
                })
                .count();
            if u64::try_from(active).map_err(|_| SchedulerRuntimeError::Core(SchedulerError::Overflow))?
                >= self.max_runnables
            {
                return Err(SchedulerRuntimeError::Admission(molten_node_host::error::Failure::invalid_harness(
                    "system-extension runnable limit exhausted",
                )));
            }
        }
        debug_assert_eq!(scheduler_command_key(command).service_id, self.service_id);
        debug_assert!(self.scheduler_profile.as_deref() == Some(profile.profile_id.as_str()));
        Ok(decision)
    }

    fn preview_choice(
        &self,
        profile: &AdmittedTimeProfile,
        policy: SchedulerPolicy,
        state: &SchedulerState,
        recorded: Option<&RunnableKey>,
        ready: Option<&[usize]>,
    ) -> std::result::Result<SchedulerChoiceDecision, SchedulerRuntimeError> {
        ensure_bound_profile(&self.scheduler_profile, profile, "scheduler")
            .map_err(SchedulerRuntimeError::Admission)?;
        let decision = preview_runnable_choice(profile, state, ChoiceInput {
            policy,
            active_generation: self.generation,
            recorded_choice: recorded,
            ready_indices: ready,
        })
        .map_err(SchedulerRuntimeError::Core)?;
        let running =
            state.runnables.iter().flatten().filter(|runnable| runnable.phase == RunnablePhase::Running).count();
        if u64::try_from(running).map_err(|_| SchedulerRuntimeError::Core(SchedulerError::Overflow))?
            >= self.max_concurrency
        {
            return Err(SchedulerRuntimeError::Admission(molten_node_host::error::Failure::invalid_harness(
                "system-extension concurrency limit exhausted",
            )));
        }
        debug_assert!(decision.index < state.runnables.len());
        debug_assert!(decision.eligible_count > 0);
        Ok(decision)
    }

    pub fn open_entropy_stream(
        &self,
        profile: &AdmittedTimeProfile,
        request: &EntropyStreamRequest,
    ) -> molten_node_host::error::Result<EntropyStreamState> {
        ensure_bound_profile(&self.entropy_profile, profile, "entropy")?;
        if !self.capability_refs.contains(&request.capability_ref) {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "entropy request lacks an admitted system-extension capability",
            ));
        }
        super::open_entropy_stream(profile, self.generation, request)
            .map_err(|error| core_error("system-extension entropy stream", error))
    }

    pub fn admit_entropy_request(&self, request: EntropyRequest) -> molten_node_host::error::Result<()> {
        let requested = request.requested_bytes();
        if requested > self.max_entropy_request_bytes {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "entropy request {requested} exceeds system-extension byte envelope {}",
                self.max_entropy_request_bytes
            )));
        }
        Ok(())
    }

    pub fn cleanup_retired_timers(&self, states: &[TimerState], retired_generation: u64) -> Vec<TimerState> {
        cleanup_generation(states, retired_generation)
    }
}
