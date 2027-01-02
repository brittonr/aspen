use molten_core::world_replay::*;

use super::super::*;
use super::model::*;
use super::support::*;
use super::validation::*;

struct PlaybackInputRecords {
    trace: CanonicalPlaybackEntry,
    capsule: CanonicalPlaybackEntry,
    plan: CanonicalPlaybackEntry,
}

struct PlaybackExecution {
    effect_attempts: u32,
    executions: Vec<PlaybackExecutionObservation>,
    captures: Vec<PlaybackCaptureObservation>,
    divergence_record: Option<CanonicalPlaybackEntry>,
    divergence_ref: Option<String>,
    matched_steps: usize,
}

struct FinishExecutionInput<'a> {
    request: &'a PlaybackBlueprintRequest,
    plan: PlaybackBlueprint,
    records: PlaybackInputRecords,
    restore: PlaybackRestoreObservation,
    admission: PlaybackAdmissionObservation,
    execution: PlaybackExecution,
    dependency_refs: &'a [String],
    receipts: &'a mut dyn WorldReplayReceiptPort,
}

struct DeniedExecutionInput<'a> {
    request: &'a PlaybackBlueprintRequest,
    plan: PlaybackBlueprint,
    records: PlaybackInputRecords,
    restore: PlaybackRestoreObservation,
    admission: PlaybackAdmissionObservation,
    dependency_refs: &'a [String],
    receipts: &'a mut dyn WorldReplayReceiptPort,
}

struct PlaybackReceiptFields<'a> {
    request: &'a PlaybackBlueprintRequest,
    boundary: PlaybackEdgeSummary,
    decision: PlaybackReceiptDecision,
    horizon: usize,
    actual_transition_refs: Vec<String>,
    divergence_ref: Option<String>,
    admission: &'a PlaybackAdmissionObservation,
    dependency_refs: &'a [String],
    diagnostics: Vec<String>,
}

// r[impl molten.world_replay.execution_boundary]
// r[impl molten.world_replay.transition_chain]
// r[impl molten.world_replay.receipts]
pub fn execute_playback(
    request: &PlaybackBlueprintRequest,
    initial_commit: &molten_world_commit_merge::world_commit::CanonicalRevision,
    dependency_refs: &[String],
    ports: PlaybackPorts<'_>,
) -> molten_node_host::error::Result<PlaybackRunOutcome> {
    if initial_commit.commit_ref != request.trace.initial_commit {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay initial commit does not match the transition trace",
        ));
    }
    validate_initial_profile(&request.trace.profile, initial_commit)?;
    validate_dependency_refs(dependency_refs)?;
    let plan = plan_playback(request).map_err(core_issues)?;
    let records = publish_input_records(request, &plan, ports.receipts)?;
    materialize_members(request, ports.materialization)?;
    let restore = restore_profile(request, initial_commit, ports.restore)?;
    let admission = ports.admission.observe_current(&request.trace, &request.capsule)?;
    validate_admission_binding(&request.trace, &request.capsule, &admission)?;
    if !admission.admitted() {
        return denied_execution_outcome(DeniedExecutionInput {
            request,
            plan,
            records,
            restore,
            admission,
            dependency_refs,
            receipts: ports.receipts,
        });
    }
    let mut observations = CapturedPlaybackObservations::new(&request.boundary, &request.trace)?;
    let execution =
        execute_playback_steps(request, &mut observations, ports.transitions, ports.capture, ports.receipts)?;
    finish_execution_outcome(FinishExecutionInput {
        request,
        plan,
        records,
        restore,
        admission,
        execution,
        dependency_refs,
        receipts: ports.receipts,
    })
}

fn publish_input_records(
    request: &PlaybackBlueprintRequest,
    plan: &PlaybackBlueprint,
    receipts: &mut dyn WorldReplayReceiptPort,
) -> molten_node_host::error::Result<PlaybackInputRecords> {
    let records = PlaybackInputRecords {
        trace: canonical_transition_trace(&request.trace)?,
        capsule: canonical_playback_capsule(&request.capsule)?,
        plan: canonical_playback_plan(plan)?,
    };
    publish_exact(receipts, &records.trace)?;
    publish_exact(receipts, &records.capsule)?;
    publish_exact(receipts, &records.plan)?;
    Ok(records)
}

fn materialize_members(
    request: &PlaybackBlueprintRequest,
    port: &mut dyn WorldReplayMaterializationPort,
) -> molten_node_host::error::Result<()> {
    for member in &request.capsule.members {
        let observation = port.materialize(member)?;
        validate_materialization(member, &observation)?;
    }
    Ok(())
}

fn restore_profile(
    request: &PlaybackBlueprintRequest,
    initial_commit: &molten_world_commit_merge::world_commit::CanonicalRevision,
    port: &mut dyn WorldReplayRestorePort,
) -> molten_node_host::error::Result<PlaybackRestoreObservation> {
    let restore = match request.trace.profile.kind {
        PlaybackProfileKind::Logical => port.restore_logical(&request.trace.profile, initial_commit)?,
        PlaybackProfileKind::Opaque => port.restore_opaque_exact(&request.trace.profile, initial_commit)?,
    };
    validate_restore(&request.trace.profile, &restore)?;
    Ok(restore)
}

// r[impl molten.world_replay_boundary.effect_sealing]
fn execute_playback_steps(
    request: &PlaybackBlueprintRequest,
    observations: &mut CapturedPlaybackObservations,
    transitions: &mut dyn WorldReplayTransitionPort,
    capture: &mut dyn WorldReplayCapturePort,
    receipts: &mut dyn WorldReplayReceiptPort,
) -> molten_node_host::error::Result<PlaybackExecution> {
    let mut execution = PlaybackExecution {
        effect_attempts: 0,
        executions: Vec::with_capacity(request.trace.steps.len()),
        captures: Vec::with_capacity(request.trace.steps.len()),
        divergence_record: None,
        divergence_ref: None,
        matched_steps: 0,
    };
    for step in &request.trace.steps {
        let observed_execution = transitions.execute_transition(step, observations)?;
        observations.finish_step(step.position)?;
        validate_execution(step, &observed_execution)?;
        let observed_capture = capture.capture_successor(step, &observed_execution)?;
        molten_preserves_shell::require_content_ref_field(
            &observed_capture.observation_ref,
            molten_preserves_shell::FieldLabel("world replay successor capture"),
        )?;
        let comparison = compare_captured_step(request, step, &observed_capture)?;
        execution.executions.push(observed_execution);
        execution.captures.push(observed_capture);
        if let Some(divergence) = comparison.divergence {
            let record = canonical_playback_divergence(&divergence)?;
            execution.divergence_ref = Some(record.record_ref.clone());
            publish_exact(receipts, &record)?;
            execution.divergence_record = Some(record);
            break;
        }
        execution.matched_steps = execution.matched_steps.checked_add(comparison.matched_steps).ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("world replay matched-step count overflowed")
        })?;
    }
    execution.effect_attempts = observations.effect_attempts();
    Ok(execution)
}

fn compare_captured_step(
    request: &PlaybackBlueprintRequest,
    step: &PlaybackTransitionStep,
    capture: &PlaybackCaptureObservation,
) -> molten_node_host::error::Result<PlaybackComparison> {
    if capture.transition.position != step.position {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay successor capture returned the wrong transition position",
        ));
    }
    let trace = PlaybackTransitionTrail {
        schema: request.trace.schema.clone(),
        trace_ref: request.trace.trace_ref.clone(),
        initial_commit: step.expected_parent.clone(),
        profile: request.trace.profile.clone(),
        steps: vec![step.clone()],
    };
    compare_playback(&trace, &request.commits, std::slice::from_ref(&capture.transition), &request.bounds)
        .map_err(core_issues)
}

fn finish_execution_outcome(input: FinishExecutionInput<'_>) -> molten_node_host::error::Result<PlaybackRunOutcome> {
    let decision = if input.execution.divergence_record.is_some() {
        PlaybackReceiptDecision::Diverged
    } else {
        PlaybackReceiptDecision::Replayed
    };
    let diagnostics = if decision == PlaybackReceiptDecision::Diverged {
        vec!["replay stopped at the earliest complete-world divergence".to_string()]
    } else {
        Vec::new()
    };
    let receipt_input = playback_receipt_input(PlaybackReceiptFields {
        request: input.request,
        boundary: boundary_summary(input.request, input.execution.effect_attempts)?,
        decision,
        horizon: input.execution.matched_steps,
        actual_transition_refs: input
            .execution
            .captures
            .iter()
            .map(|capture| capture.observation_ref.clone())
            .collect(),
        divergence_ref: input.execution.divergence_ref.clone(),
        admission: &input.admission,
        dependency_refs: input.dependency_refs,
        diagnostics,
    });
    let (receipt, receipt_record) = canonicalize_playback_attestation(receipt_input)?;
    publish_exact(input.receipts, &receipt_record)?;
    Ok(PlaybackRunOutcome {
        plan: input.plan,
        trace_record: input.records.trace,
        capsule_record: input.records.capsule,
        plan_record: input.records.plan,
        restore: input.restore,
        admission: input.admission,
        executions: input.execution.executions,
        captures: input.execution.captures,
        divergence_record: input.execution.divergence_record,
        receipt,
        receipt_record,
    })
}

fn denied_execution_outcome(input: DeniedExecutionInput<'_>) -> molten_node_host::error::Result<PlaybackRunOutcome> {
    let receipt_input = playback_receipt_input(PlaybackReceiptFields {
        request: input.request,
        boundary: boundary_summary(input.request, 0)?,
        decision: PlaybackReceiptDecision::Denied,
        horizon: 0,
        actual_transition_refs: Vec::new(),
        divergence_ref: None,
        admission: &input.admission,
        dependency_refs: input.dependency_refs,
        diagnostics: vec!["current replay admission denied".to_string()],
    });
    let (receipt, receipt_record) = canonicalize_playback_attestation(receipt_input)?;
    publish_exact(input.receipts, &receipt_record)?;
    Ok(PlaybackRunOutcome {
        plan: input.plan,
        trace_record: input.records.trace,
        capsule_record: input.records.capsule,
        plan_record: input.records.plan,
        restore: input.restore,
        admission: input.admission,
        executions: Vec::new(),
        captures: Vec::new(),
        divergence_record: None,
        receipt,
        receipt_record,
    })
}

fn playback_receipt_input(fields: PlaybackReceiptFields<'_>) -> PlaybackReceipt {
    PlaybackReceipt {
        schema: WORLD_REPLAY_RECEIPT_SCHEMA.to_string(),
        receipt_ref: placeholder_ref(),
        decision: fields.decision,
        trace_ref: fields.request.trace.trace_ref.clone(),
        capsule_ref: fields.request.capsule.capsule_ref.clone(),
        profile_ref: fields.request.trace.profile.profile_ref.as_str().to_string(),
        horizon: fields.horizon,
        actual_transition_refs: fields.actual_transition_refs,
        divergence_ref: fields.divergence_ref,
        current_admission_ref: Some(fields.admission.observation_ref.clone()),
        dependency_refs: fields.dependency_refs.to_vec(),
        diagnostics: fields.diagnostics,
        boundary: fields.boundary,
        non_claims: playback_non_claims(),
    }
}
