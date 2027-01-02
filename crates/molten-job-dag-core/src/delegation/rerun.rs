//! Replay of a local worker schedule receipt against its request, result, and the stage order,
//! outputs and diagnostics a replay expects.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const REPLAY_DIAGNOSTICS_LABEL: &str = "job worker replay diagnostics";

/// Bind `input.schedule` to its request and result: every mismatch becomes a diagnostic and the
/// report's decision is `deny`; malformed expectations are refused outright.
// r[impl molten.job_dag.no_std_job_dag_kernel]
pub fn validate_worker_schedule_replay<V>(
    input: WorkerScheduleReplayInput<'_, V>,
) -> Result<WorkerScheduleReplayReport> {
    validate_refs(input.expected_output_refs, "job worker replay expected output ref")?;
    ensure_count_at_most(input.expected_stage_order.len(), MAX_JOB_NODES, "job worker replay stage order")?;
    ensure_count_at_most(input.expected_diagnostics.len(), MAX_JOB_REFS, REPLAY_DIAGNOSTICS_LABEL)?;
    validate_node_ids(input.expected_stage_order)?;
    let mut diagnostics = Vec::new();
    if input.schedule.job_ref != input.request.job_ref {
        push_bounded(
            &mut diagnostics,
            "job worker schedule job ref does not match request".to_string(),
            MAX_JOB_REFS,
            REPLAY_DIAGNOSTICS_LABEL,
        )?;
    }
    if input.schedule.request_ref != input.request.request_ref {
        push_bounded(
            &mut diagnostics,
            "job worker schedule request ref does not match request".to_string(),
            MAX_JOB_REFS,
            REPLAY_DIAGNOSTICS_LABEL,
        )?;
    }
    if input.schedule.diagnostics != input.expected_diagnostics {
        push_bounded(
            &mut diagnostics,
            "job worker schedule diagnostics diverge from replay expectation".to_string(),
            MAX_JOB_REFS,
            REPLAY_DIAGNOSTICS_LABEL,
        )?;
    }
    let completed_indices = match input.result {
        Some(result) => {
            let (completed_indices, result_diagnostics) = result_completion(&input, result)?;
            extend_cloned_bounded(&mut diagnostics, &result_diagnostics, MAX_JOB_REFS, REPLAY_DIAGNOSTICS_LABEL)?;
            completed_indices
        }
        None => {
            if input.schedule.decision == "pass" {
                push_bounded(
                    &mut diagnostics,
                    "passing job worker schedule replay requires worker result".to_string(),
                    MAX_JOB_REFS,
                    REPLAY_DIAGNOSTICS_LABEL,
                )?;
            }
            Vec::new()
        }
    };
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let value = replay_value(&input, decision, &completed_indices, &diagnostics);
    debug_assert_eq!(diagnostics.is_empty(), decision == "pass");
    debug_assert!(diagnostics.iter().all(|item| !item.is_empty()));
    Ok(WorkerScheduleReplayReport {
        replay_ref: canonical_hash(&value),
        decision: decision.to_string(),
        completed_indices,
        diagnostics,
        value,
    })
}

/// The completed stage indices and mismatch diagnostics of `result` against the schedule and the
/// replay expectation.
fn result_completion<V>(
    input: &WorkerScheduleReplayInput<'_, V>,
    result: &WorkerResult<V>,
) -> Result<(Vec<u64>, Vec<String>)> {
    let mut diagnostics = Vec::new();
    if input.schedule.result_ref.as_deref() != Some(result.result_ref.as_str()) {
        push_bounded(
            &mut diagnostics,
            "job worker schedule result ref does not match worker result".to_string(),
            MAX_JOB_REFS,
            REPLAY_DIAGNOSTICS_LABEL,
        )?;
    }
    let actual_stage_order = result.stage_receipt_refs.iter().map(|(stage_id, _)| stage_id.clone()).collect::<Vec<_>>();
    let mut completed_indices = Vec::new();
    for (index, _) in actual_stage_order.iter().enumerate() {
        push_bounded(
            &mut completed_indices,
            count_as_u64(index, "job worker replay completed index")?,
            MAX_JOB_NODES,
            "job worker replay completed indices",
        )?;
    }
    if actual_stage_order != input.expected_stage_order {
        push_bounded(
            &mut diagnostics,
            "job worker schedule stage order does not match replay expectation".to_string(),
            MAX_JOB_REFS,
            REPLAY_DIAGNOSTICS_LABEL,
        )?;
    }
    if result.output_refs != input.expected_output_refs {
        push_bounded(
            &mut diagnostics,
            "job worker schedule output refs do not match replay expectation".to_string(),
            MAX_JOB_REFS,
            REPLAY_DIAGNOSTICS_LABEL,
        )?;
    }
    debug_assert_eq!(completed_indices.len(), actual_stage_order.len());
    debug_assert!(diagnostics.iter().all(|item| !item.is_empty()));
    Ok((completed_indices, diagnostics))
}

fn replay_value<V>(
    input: &WorkerScheduleReplayInput<'_, V>,
    decision: &str,
    completed_indices: &[u64],
    diagnostics: &[String],
) -> PackedValue {
    record("job-worker-schedule-replay-v1", vec![
        record("decision", vec![string(decision)]),
        record("schedule", vec![string(&input.schedule.receipt_ref)]),
        record("request", vec![string(&input.request.request_ref)]),
        record("stages", vec![strings_value(input.expected_stage_order)]),
        record("completed", vec![sequence(
            completed_indices.iter().map(|index| u64_value(*index)).collect(),
        )]),
        record("outputs", vec![refs_sequence(input.expected_output_refs)]),
        record("diagnostics", vec![strings_value(diagnostics)]),
        checks_value(&[("schedule-replay", decision), ("stage-order-bound", decision)]),
    ])
}
