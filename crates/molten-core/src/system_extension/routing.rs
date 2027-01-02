#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackEvent {
    pub callback: super::CallbackKind,
    pub generation: super::Generation,
    pub incarnation: super::Incarnation,
    pub event_ref: String,
    pub payload_ref: Option<String>,
    pub accounted_bytes: u64,
    pub logical_tick: u64,
    pub deadline_tick: Option<u64>,
    pub cancellation_requested: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackInvocation {
    pub callback: super::CallbackKind,
    pub generation: super::Generation,
    pub incarnation: super::Incarnation,
    pub sequence: u64,
    pub event_ref: String,
    pub payload_ref: Option<String>,
    pub logical_tick: u64,
    pub deadline_tick: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackDispatchPlan {
    pub decision: super::AdmissionDecision,
    pub invocation: Option<CallbackInvocation>,
    pub next_usage: super::ResourceUsage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DispatchIssue {
    CallbackNotDeclared(super::CallbackKind),
    CallbackIllegalInPhase {
        callback: super::CallbackKind,
        phase: super::LifecyclePhase,
    },
    StaleGeneration {
        actual: u64,
        active: u64,
    },
    StaleIncarnation {
        actual: u64,
        active: u64,
    },
    MalformedEventRef(String),
    MalformedPayloadRef(String),
    MissingDeadline,
    DeadlineExpired {
        deadline: u64,
        logical_tick: u64,
    },
    DeadlineExceedsEnvelope {
        deadline: u64,
        maximum: u64,
    },
    DeadlineOverflow,
    CancellationRequested,
    SequenceOverflow,
    Resource(super::ResourceIssue),
}

// r[impl molten.system_extension.callbacks]
// r[impl molten.system_extension.lifecycle]
// r[impl molten.system_extension.incarnation_fencing]
pub fn plan_callback_dispatch(
    manifest: &super::AdmittedSystemExtensionManifest,
    state: &super::LifecycleState,
    usage: super::ResourceUsage,
    event: &CallbackEvent,
    invocation_sequence: u64,
) -> Result<CallbackDispatchPlan, Vec<DispatchIssue>> {
    let issues = validate_callback_event(manifest, state, event);
    if !issues.is_empty() {
        return Err(issues);
    }
    let resource_plan = super::plan_resource_admission(&manifest.resources, usage, event.accounted_bytes)
        .map_err(|resource_issues| resource_issues.into_iter().map(DispatchIssue::Resource).collect::<Vec<_>>())?;
    if resource_plan.decision != super::AdmissionDecision::Schedule {
        return Ok(CallbackDispatchPlan {
            decision: resource_plan.decision,
            invocation: None,
            next_usage: resource_plan.next_usage,
        });
    }
    let sequence = invocation_sequence.checked_add(1).ok_or_else(|| vec![DispatchIssue::SequenceOverflow])?;
    let deadline_tick = event.deadline_tick.ok_or_else(|| vec![DispatchIssue::MissingDeadline])?;
    debug_assert_eq!(event.generation, state.generation);
    debug_assert!(deadline_tick >= event.logical_tick);
    Ok(CallbackDispatchPlan {
        decision: super::AdmissionDecision::Schedule,
        invocation: Some(CallbackInvocation {
            callback: event.callback,
            generation: event.generation,
            incarnation: event.incarnation,
            sequence,
            event_ref: event.event_ref.clone(),
            payload_ref: event.payload_ref.clone(),
            logical_tick: event.logical_tick,
            deadline_tick,
        }),
        next_usage: resource_plan.next_usage,
    })
}

fn validate_callback_event(
    manifest: &super::AdmittedSystemExtensionManifest,
    state: &super::LifecycleState,
    event: &CallbackEvent,
) -> Vec<DispatchIssue> {
    let mut issues = Vec::new();
    if !manifest.declares_callback(event.callback) {
        issues.push(DispatchIssue::CallbackNotDeclared(event.callback));
    }
    if !callback_allowed_in_phase(event.callback, state.phase) {
        issues.push(DispatchIssue::CallbackIllegalInPhase {
            callback: event.callback,
            phase: state.phase,
        });
    }
    if event.generation != state.generation {
        issues.push(DispatchIssue::StaleGeneration {
            actual: event.generation.get(),
            active: state.generation.get(),
        });
    }
    if event.incarnation != state.incarnation {
        issues.push(DispatchIssue::StaleIncarnation {
            actual: event.incarnation.get(),
            active: state.incarnation.get(),
        });
    }
    if !super::valid_ref(&event.event_ref) {
        issues.push(DispatchIssue::MalformedEventRef(event.event_ref.clone()));
    }
    if let Some(payload_ref) = &event.payload_ref
        && !super::valid_ref(payload_ref)
    {
        issues.push(DispatchIssue::MalformedPayloadRef(payload_ref.clone()));
    }
    match event.deadline_tick {
        None => issues.push(DispatchIssue::MissingDeadline),
        Some(deadline) if deadline < event.logical_tick => issues.push(DispatchIssue::DeadlineExpired {
            deadline,
            logical_tick: event.logical_tick,
        }),
        Some(deadline) => match event.logical_tick.checked_add(manifest.resources.callback_deadline_ticks) {
            None => issues.push(DispatchIssue::DeadlineOverflow),
            Some(maximum) if deadline > maximum => {
                issues.push(DispatchIssue::DeadlineExceedsEnvelope { deadline, maximum });
            }
            Some(_) => {}
        },
    }
    if event.cancellation_requested {
        issues.push(DispatchIssue::CancellationRequested);
    }
    debug_assert!(event.generation == state.generation || !issues.is_empty());
    debug_assert!(!event.cancellation_requested || !issues.is_empty());
    issues
}

fn callback_allowed_in_phase(callback: super::CallbackKind, phase: super::LifecyclePhase) -> bool {
    match callback {
        super::CallbackKind::Initialize => phase == super::LifecyclePhase::Initializing,
        super::CallbackKind::Start => phase == super::LifecyclePhase::Starting,
        super::CallbackKind::Request
        | super::CallbackKind::Message
        | super::CallbackKind::StreamOpen
        | super::CallbackKind::StreamEvent
        | super::CallbackKind::Timer
        | super::CallbackKind::Health => phase == super::LifecyclePhase::Running,
        super::CallbackKind::Checkpoint => phase == super::LifecyclePhase::Checkpointing,
        super::CallbackKind::Recover => {
            matches!(
                phase,
                super::LifecyclePhase::Recovering
                    | super::LifecyclePhase::Upgrading
                    | super::LifecyclePhase::RollingBack
            )
        }
        super::CallbackKind::Drain => phase == super::LifecyclePhase::Draining,
        super::CallbackKind::Shutdown => phase == super::LifecyclePhase::ShuttingDown,
    }
}
