//! Event-by-event replay of a submitted history against the admitted plan and profile bounds.

/// Borrowed admission inputs shared by every replayed event.
pub(super) struct Context<'a> {
    pub(super) admitted: &'a crate::profile::Admitted,
    pub(super) plan: &'a crate::generator::OperationPlan,
    pub(super) history: &'a super::Document,
}

#[derive(Default)]
pub(super) struct ValidationState<'a> {
    time: u64,
    pub(super) attempts: alloc::collections::BTreeMap<
        alloc::string::String,
        (&'a crate::generator::PlannedOperation, Option<super::Outcome>),
    >,
    pub(super) logical: alloc::collections::BTreeMap<alloc::string::String, u32>,
    active: alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    pub(super) uncertain: u64,
    faults: alloc::collections::BTreeMap<alloc::string::String, u8>,
    pub(super) applied: u64,
    pub(super) observed: u64,
}

/// Invoke fields checked against the planned operation and retry chain.
struct Invocation<'e> {
    logical_operation_id: &'e alloc::string::String,
    id: &'e alloc::string::String,
    retry_of_attempt: &'e Option<alloc::string::String>,
    process: &'e alloc::string::String,
    object_key: &'e alloc::string::String,
    input: &'e super::Input,
    source_artifact: &'e alloc::string::String,
}

pub(super) fn validate_header<F>(
    admitted: &crate::profile::Admitted,
    history: &super::Document,
    encoded_len: F,
) -> Result<(), super::Issue>
where
    F: FnOnce(&super::Document) -> Result<u64, super::Issue>,
{
    let profile = admitted.profile();
    let bounds = &history.profile.bounds;
    let attempts = u64::from(profile.operations).saturating_mul(u64::from(profile.evidence.max_attempts_per_operation));
    let has_identity_mismatch = history.schema_version != 2
        || history.workload_profile != admitted.profile_ref()
        || history.profile.profile_id != admitted.profile_ref();
    let has_model_mismatch = history.profile.model != "register"
        || history.profile.independent_key_decomposition
        || !crate::profile::is_ref(&history.source_artifact);
    let has_operation_bound_mismatch = bounds.max_operations != attempts || bounds.max_depth != attempts;
    let has_checker_mismatch = bounds.max_states != profile.evidence.checker_states
        || bounds.max_branches != profile.evidence.checker_branches;
    let has_resource_mismatch = bounds.max_memo_bytes != profile.evidence.checker_memo_bytes
        || bounds.max_reductions != profile.evidence.checker_reductions;
    if has_identity_mismatch || has_model_mismatch || has_operation_bound_mismatch {
        return Err(super::Issue::Profile);
    }
    if has_checker_mismatch || has_resource_mismatch {
        return Err(super::Issue::Profile);
    }
    if history.events.len() as u64 > u64::from(profile.evidence.max_events)
        || encoded_len(history)? > profile.evidence.max_bytes
    {
        return Err(super::Issue::Bounds);
    }
    debug_assert_eq!(history.schema_version, 2);
    debug_assert_eq!(history.workload_profile, admitted.profile_ref());
    Ok(())
}

pub(super) fn validate_event<'a>(
    context: &Context<'a>,
    mut state: ValidationState<'a>,
    indexed: (usize, &super::Event),
) -> Result<ValidationState<'a>, super::Issue> {
    let (index, event) = indexed;
    let (event_index, time) = event_clock(event);
    if event_index != index as u64 || time < state.time {
        return Err(super::Issue::Order);
    }
    debug_assert_eq!(event_index, index as u64);
    debug_assert!(time >= state.time);
    state.time = time;
    match event {
        super::Event::Invoke {
            logical_operation_id,
            attempt_id: id,
            retry_of_attempt,
            process,
            object_key,
            input,
            source_artifact,
            ..
        } => validate_invoke(context, state, &Invocation {
            logical_operation_id,
            id,
            retry_of_attempt,
            process,
            object_key,
            input,
            source_artifact,
        }),
        super::Event::Complete {
            attempt_id,
            outcome,
            output,
            finalization: None,
            ..
        } => validate_complete(context, state, attempt_id, *outcome, *output),
        super::Event::Complete {
            finalization: Some(_), ..
        } => Err(super::Issue::Outcome),
        super::Event::Fault {
            fault_attempt_id,
            phase,
            effect_record_ref,
            ..
        } => validate_fault(state, FaultRecord {
            id: fault_attempt_id,
            phase,
            reference: effect_record_ref,
        }),
        super::Event::Lifecycle { phase, .. } => {
            if phase.is_empty() || phase.len() > 128 {
                return Err(super::Issue::Identity);
            }
            Ok(state)
        }
    }
}

/// Producer-recorded `(event_index, controller_time_ns)` of any event kind.
fn validate_complete<'a>(
    context: &Context<'a>,
    mut state: ValidationState<'a>,
    attempt_id: &str,
    outcome: super::Outcome,
    output: Option<crate::generator::Value>,
) -> Result<ValidationState<'a>, super::Issue> {
    let (operation, previous) = state.attempts.get_mut(attempt_id).ok_or(super::Issue::Incomplete)?;
    if previous.is_some() {
        return Err(super::Issue::Outcome);
    }
    if outcome == super::Outcome::Ok {
        super::validate_output(context.admitted, operation, output)?;
    } else if output.is_some() {
        return Err(super::Issue::Outcome);
    }
    if outcome == super::Outcome::Info {
        state.uncertain = state.uncertain.saturating_add(1);
    }
    *previous = Some(outcome);
    state.active.remove(&operation.process);
    Ok(state)
}

fn event_clock(event: &super::Event) -> (u64, u64) {
    match event {
        super::Event::Invoke {
            event_index,
            controller_time_ns,
            ..
        }
        | super::Event::Complete {
            event_index,
            controller_time_ns,
            ..
        }
        | super::Event::Fault {
            event_index,
            controller_time_ns,
            ..
        }
        | super::Event::Lifecycle {
            event_index,
            controller_time_ns,
            ..
        } => (*event_index, *controller_time_ns),
    }
}

fn validate_invoke<'a>(
    context: &Context<'a>,
    mut state: ValidationState<'a>,
    invocation: &Invocation<'_>,
) -> Result<ValidationState<'a>, super::Issue> {
    let operation = context
        .plan
        .operations
        .iter()
        .find(|operation| &operation.id == invocation.logical_operation_id)
        .ok_or(super::Issue::Identity)?;
    let ordinal = state.logical.get(invocation.logical_operation_id).copied().unwrap_or(0);
    if ordinal >= context.admitted.profile().evidence.max_attempts_per_operation {
        return Err(super::Issue::Bounds);
    }
    let previous = ordinal.checked_sub(1).map(|previous| super::attempt_id(operation, previous));
    let has_attempt_mismatch =
        invocation.id != &super::attempt_id(operation, ordinal) || invocation.retry_of_attempt != &previous;
    let has_target_mismatch =
        invocation.process != &operation.process || invocation.object_key != &operation.object_key;
    let has_payload_mismatch = invocation.input != &super::operation_input(operation)
        || invocation.source_artifact != &context.history.source_artifact;
    if has_attempt_mismatch || has_target_mismatch || has_payload_mismatch {
        return Err(super::Issue::Identity);
    }
    // A retry follows only a completed attempt that did not succeed: an uncertain one, or a definite
    // pre-effect denial, which took no effect. An acknowledged or still pending attempt is final.
    if let Some(previous) = previous
        && !matches!(
            state.attempts.get(&previous).map(|(_, outcome)| *outcome),
            Some(Some(super::Outcome::Info | super::Outcome::Fail))
        )
    {
        return Err(super::Issue::Retry);
    }
    if state.active.contains_key(invocation.process)
        || state.active.len() as u64 >= u64::from(context.admitted.profile().concurrency)
    {
        return Err(super::Issue::Bounds);
    }
    state.logical.insert(invocation.logical_operation_id.clone(), ordinal.saturating_add(1));
    state.active.insert(invocation.process.clone(), invocation.id.clone());
    state.attempts.insert(invocation.id.clone(), (operation, None));
    debug_assert!(state.active.contains_key(invocation.process));
    debug_assert!(state.attempts.contains_key(invocation.id));
    Ok(state)
}

struct FaultRecord<'a> {
    id: &'a str,
    phase: &'a str,
    reference: &'a Option<alloc::string::String>,
}

fn validate_fault<'a>(
    mut state: ValidationState<'a>,
    record: FaultRecord<'_>,
) -> Result<ValidationState<'a>, super::Issue> {
    if record.id.is_empty() || record.id.len() > 512 {
        return Err(super::Issue::Identity);
    }
    let stage = match record.phase {
        "selected" => 1,
        "applied" => 2,
        "observed" => 3,
        _ => return Err(super::Issue::Order),
    };
    if state.faults.get(record.id).copied().unwrap_or(0).saturating_add(1) != stage {
        return Err(super::Issue::Order);
    }
    if stage > 1 && !record.reference.as_deref().is_some_and(crate::profile::is_ref) {
        return Err(super::Issue::Identity);
    }
    if stage == 2 {
        state.applied = state.applied.saturating_add(1);
    }
    if stage == 3 {
        state.observed = state.observed.saturating_add(1);
    }
    state.faults.insert(record.id.into(), stage);
    debug_assert!(!record.id.is_empty());
    debug_assert_eq!(state.faults.get(record.id).copied(), Some(stage));
    Ok(state)
}
