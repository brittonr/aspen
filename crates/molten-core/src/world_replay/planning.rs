use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[impl molten.world_replay.transition_chain]
// r[impl molten.world_replay.capsule]
pub fn plan_playback(request: &PlaybackBlueprintRequest) -> Result<PlaybackBlueprint, Vec<PlaybackIssue>> {
    let issues = validate_playback_plan_call(request);
    if !issues.is_empty() {
        return Err(issues);
    }
    let mut plan = PlaybackBlueprint {
        schema: WORLD_REPLAY_PLAN_SCHEMA.to_string(),
        plan_ref: placeholder_ref(),
        trace_ref: request.trace.trace_ref.clone(),
        capsule_ref: request.capsule.capsule_ref.clone(),
        profile: request.trace.profile.clone(),
        inventory_ref: request.boundary.inventory.inventory_ref.clone(),
        ledger_ref: request.boundary.ledger.ledger_ref.clone(),
        operations: build_operations(request)?,
        current_admission_required: true,
        non_claims: playback_non_claims(),
    };
    plan.plan_ref = identify_playback_plan(&plan).map_err(|issue| vec![issue])?;
    let plan_issues = validate_playback_plan(&plan);
    if !plan_issues.is_empty() {
        return Err(plan_issues);
    }
    debug_assert!(plan.current_admission_required);
    debug_assert!(valid_reference(&plan.plan_ref));
    Ok(plan)
}

fn build_operations(request: &PlaybackBlueprintRequest) -> Result<Vec<PlaybackOperation>, Vec<PlaybackIssue>> {
    let max_operations = operation_capacity(request)?;
    let mut operations = Vec::with_capacity(max_operations);
    operations.extend(request.capsule.members.iter().map(|member| PlaybackOperation {
        kind: PlaybackOperationKind::MaterializeMember,
        position: None,
        subject_ref: member.object_ref.clone(),
    }));
    operations.push(PlaybackOperation {
        kind: PlaybackOperationKind::AdmitObservationBoundary,
        position: None,
        subject_ref: request.boundary.ledger.ledger_ref.clone(),
    });
    operations.push(PlaybackOperation {
        kind: match request.trace.profile.kind {
            PlaybackProfileKind::Logical => PlaybackOperationKind::RestoreLogicalProfile,
            PlaybackProfileKind::Opaque => PlaybackOperationKind::RestoreOpaqueProfile,
        },
        position: None,
        subject_ref: request.trace.initial_commit.as_str().to_string(),
    });
    operations.push(PlaybackOperation {
        kind: PlaybackOperationKind::RecheckCurrentAdmission,
        position: None,
        subject_ref: request.trace.profile.profile_ref.as_str().to_string(),
    });
    operations.extend(request.trace.steps.iter().flat_map(|step| {
        [
            PlaybackOperation {
                kind: PlaybackOperationKind::ExecuteTransition,
                position: Some(step.position),
                subject_ref: step.input.input_ref.clone(),
            },
            PlaybackOperation {
                kind: PlaybackOperationKind::CaptureSuccessor,
                position: Some(step.position),
                subject_ref: step.expected_successor.as_str().to_string(),
            },
            PlaybackOperation {
                kind: PlaybackOperationKind::CompareSuccessor,
                position: Some(step.position),
                subject_ref: step.expected_successor.as_str().to_string(),
            },
        ]
    }));
    operations.push(PlaybackOperation {
        kind: PlaybackOperationKind::PublishReceipt,
        position: None,
        subject_ref: request.capsule.capsule_ref.clone(),
    });
    debug_assert_eq!(operations.len(), max_operations);
    debug_assert!(operations.last().is_some_and(|op| op.kind == PlaybackOperationKind::PublishReceipt));
    Ok(operations)
}

fn operation_capacity(request: &PlaybackBlueprintRequest) -> Result<usize, Vec<PlaybackIssue>> {
    let step_operations = request
        .trace
        .steps
        .len()
        .checked_mul(WORLD_REPLAY_OPERATIONS_PER_STEP)
        .ok_or_else(operation_count_issue)?;
    request
        .capsule
        .members
        .len()
        .checked_add(step_operations)
        .and_then(|count| count.checked_add(WORLD_REPLAY_FIXED_OPERATIONS))
        .ok_or_else(operation_count_issue)
}

fn operation_count_issue() -> Vec<PlaybackIssue> {
    vec![PlaybackIssue::InvalidBounds("operation-count")]
}

fn placeholder_ref() -> String {
    const ZERO_DIGEST: &str = "0000000000000000000000000000000000000000000000000000000000000000";
    format!("blake3:{ZERO_DIGEST}")
}
