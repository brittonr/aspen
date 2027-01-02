use super::super::*;

pub(in super::super) struct GcStepInput<'a> {
    pub(in super::super) root: &'a Path,
    pub(in super::super) bundle_dir: &'a Path,
    pub(in super::super) ledger_root: &'a Path,
    pub(in super::super) registry_root: &'a Path,
    pub(in super::super) state_root_ref: &'a str,
    pub(in super::super) checkpoints: &'a mut StepCheckpointBuffers,
}

pub(in super::super) fn record_gc_steps(input: GcStepInput<'_>) -> Result<GcRun> {
    let GcStepInput {
        root,
        bundle_dir,
        ledger_root,
        registry_root,
        state_root_ref,
        checkpoints,
    } = input;
    let retention_gc = run_gc_workflow(GcWorkflowInput {
        root,
        bundle_dir,
        ledger_root,
        registry_root,
    })?;
    record_gc_plan_steps(checkpoints, state_root_ref, &retention_gc)?;
    record_gc_review_steps(checkpoints, state_root_ref, &retention_gc)?;
    Ok(retention_gc)
}

pub(in super::super) fn record_gc_plan_steps(
    checkpoints: &mut StepCheckpointBuffers,
    state_root_ref: &str,
    retention_gc: &GcRun,
) -> Result<()> {
    debug_assert!(!state_root_ref.is_empty());
    debug_assert!(!retention_gc.plan_ref.is_empty());
    push_step_checkpoint(checkpoints, StepCheckpointInput {
        name: "plan-retention-gc",
        request_ref: Some(&retention_gc.object_ref),
        receipt_ref: Some(&retention_gc.plan_ref),
        result_ref: Some(&retention_gc.plan_ref),
        decision: &retention_gc.plan_decision,
        replay_status: "deterministic",
        mandatory: true,
        artifact_refs: std::slice::from_ref(&retention_gc.plan_ref),
        diagnostics: &retention_gc.plan_diagnostics,
        state_root_ref,
    })?;
    push_step_checkpoint(checkpoints, StepCheckpointInput {
        name: "apply-retention-gc-plan",
        request_ref: Some(&retention_gc.plan_ref),
        receipt_ref: Some(&retention_gc.apply_ref),
        result_ref: Some(&retention_gc.apply_ref),
        decision: &retention_gc.apply_decision,
        replay_status: "recorded",
        mandatory: true,
        artifact_refs: std::slice::from_ref(&retention_gc.apply_ref),
        diagnostics: &retention_gc.apply_diagnostics,
        state_root_ref,
    })?;
    push_step_checkpoint(checkpoints, StepCheckpointInput {
        name: "execute-retention-gc",
        request_ref: Some(&retention_gc.apply_ref),
        receipt_ref: Some(&retention_gc.execution_ref),
        result_ref: Some(&retention_gc.execution_ref),
        decision: &retention_gc.execution_decision,
        replay_status: "deterministic",
        mandatory: true,
        artifact_refs: std::slice::from_ref(&retention_gc.execution_ref),
        diagnostics: &retention_gc.execution_diagnostics,
        state_root_ref,
    })
}

pub(in super::super) fn record_gc_review_steps(
    checkpoints: &mut StepCheckpointBuffers,
    state_root_ref: &str,
    retention_gc: &GcRun,
) -> Result<()> {
    debug_assert!(!state_root_ref.is_empty());
    debug_assert!(!retention_gc.audit_ref.is_empty());
    push_step_checkpoint(checkpoints, StepCheckpointInput {
        name: "audit-retention-gc",
        request_ref: Some(&retention_gc.execution_ref),
        receipt_ref: Some(&retention_gc.audit_ref),
        result_ref: Some(&retention_gc.audit_ref),
        decision: &retention_gc.audit_decision,
        replay_status: "deterministic",
        mandatory: true,
        artifact_refs: std::slice::from_ref(&retention_gc.audit_ref),
        diagnostics: &retention_gc.audit_diagnostics,
        state_root_ref,
    })?;
    push_step_checkpoint(checkpoints, StepCheckpointInput {
        name: "export-retention-gc-bundle",
        request_ref: Some(&retention_gc.explain_ref),
        receipt_ref: Some(&retention_gc.bundle_verify_ref),
        result_ref: Some(&retention_gc.bundle_ref),
        decision: &retention_gc.bundle_verify_decision,
        replay_status: "recorded",
        mandatory: true,
        artifact_refs: &[
            retention_gc.bundle_ref.clone(),
            retention_gc.bundle_profile_ref.clone(),
            retention_gc.bundle_verify_ref.clone(),
        ],
        diagnostics: &retention_gc.bundle_diagnostics,
        state_root_ref,
    })?;
    push_step_checkpoint(checkpoints, StepCheckpointInput {
        name: "search-retention-gc-catalog",
        request_ref: Some(&retention_gc.catalog_request_ref),
        receipt_ref: Some(&retention_gc.catalog_receipt_ref),
        result_ref: Some(&retention_gc.catalog_response_ref),
        decision: &retention_gc.catalog_decision,
        replay_status: "deterministic",
        mandatory: true,
        artifact_refs: &retention_gc.artifact_refs,
        diagnostics: &[],
        state_root_ref,
    })
}

pub(in super::super) struct FinishInput<'a> {
    pub(in super::super) ledger_root: &'a Path,
    pub(in super::super) state_root_ref: &'a str,
    pub(in super::super) startup_ref: &'a str,
    pub(in super::super) node_started: &'a crate::kernel::NodeRuntimeStart,
    pub(in super::super) installed: &'a crate::objects::ArtifactInstall,
    pub(in super::super) job: &'a JobRun,
    pub(in super::super) retention_gc: &'a GcRun,
    pub(in super::super) step_checkpoints: StepCheckpointBuffers,
    pub(in super::super) policy_refs: &'a [String],
    pub(in super::super) capability_refs: &'a [String],
    pub(in super::super) resource_refs: &'a [String],
    pub(in super::super) gate_receipt_refs: Vec<String>,
    pub(in super::super) repro_bundle_refs: Vec<String>,
    pub(in super::super) harness_gate_refs: Vec<String>,
    pub(in super::super) catalog_query_refs: Vec<String>,
    pub(in super::super) repro_verify_refs: Vec<String>,
    pub(in super::super) replay_index_refs: Vec<String>,
}

pub(in super::super) struct ReplayShutdownInput<'a> {
    pub(in super::super) state_root_ref: &'a str,
    pub(in super::super) startup_ref: &'a str,
    pub(in super::super) node_started: &'a crate::kernel::NodeRuntimeStart,
    pub(in super::super) installed: &'a crate::objects::ArtifactInstall,
    pub(in super::super) job: &'a JobRun,
    pub(in super::super) step_checkpoints: StepCheckpointBuffers,
    pub(in super::super) replay_index_refs: Vec<String>,
}

pub(in super::super) struct ReplayShutdown {
    pub(in super::super) replay_verify: crate::playback::ReplayVerifyReceipt,
    pub(in super::super) replay_index: crate::playback::ReplayIndexReceipt,
    pub(in super::super) shutdown_ref: String,
    pub(in super::super) health_ref: String,
    pub(in super::super) step_checkpoints: StepCheckpointBuffers,
    pub(in super::super) replay_index_refs: Vec<String>,
}

pub(in super::super) struct ReplayStep {
    pub(in super::super) replay_verify: crate::playback::ReplayVerifyReceipt,
    pub(in super::super) replay_index: crate::playback::ReplayIndexReceipt,
    pub(in super::super) replay_index_refs: Vec<String>,
}

pub(in super::super) struct ShutdownStepInput<'a> {
    pub(in super::super) state_root_ref: &'a str,
    pub(in super::super) startup_ref: &'a str,
    pub(in super::super) node_started: &'a crate::kernel::NodeRuntimeStart,
    pub(in super::super) installed: &'a crate::objects::ArtifactInstall,
    pub(in super::super) job: &'a JobRun,
    pub(in super::super) checkpoints: &'a mut StepCheckpointBuffers,
}

pub(in super::super) struct ShutdownStep {
    pub(in super::super) shutdown_ref: String,
    pub(in super::super) health_ref: String,
}

pub(in super::super) fn record_replay_shutdown(input: ReplayShutdownInput<'_>) -> Result<ReplayShutdown> {
    let ReplayShutdownInput {
        state_root_ref,
        startup_ref,
        node_started,
        installed,
        job,
        mut step_checkpoints,
        replay_index_refs,
    } = input;
    let replay = record_replay_step(state_root_ref, &mut step_checkpoints, replay_index_refs)?;
    let shutdown = record_shutdown_step(ShutdownStepInput {
        state_root_ref,
        startup_ref,
        node_started,
        installed,
        job,
        checkpoints: &mut step_checkpoints,
    })?;
    debug_assert!(!shutdown.shutdown_ref.is_empty());
    debug_assert!(!shutdown.health_ref.is_empty());
    Ok(ReplayShutdown {
        replay_verify: replay.replay_verify,
        replay_index: replay.replay_index,
        shutdown_ref: shutdown.shutdown_ref,
        health_ref: shutdown.health_ref,
        step_checkpoints,
        replay_index_refs: replay.replay_index_refs,
    })
}

pub(in super::super) fn record_replay_step(
    state_root_ref: &str,
    checkpoints: &mut StepCheckpointBuffers,
    mut replay_index_refs: Vec<String>,
) -> Result<ReplayStep> {
    let replay_verify = crate::playback::verify_fixture_value(crate::playback::ReplayFixtureVariant::Baseline)?;
    let replay_index = crate::playback::index_replay_evidence(&[crate::playback::ReplayIndexInput {
        expected_ref: Some(replay_verify.receipt_ref.clone()),
        value: replay_verify.value.clone(),
    }])?;
    replay_index_refs.push_limited_value(
        replay_index.index_ref.clone(),
        MAX_OPERATOR_REFS,
        "dogfood replay index refs",
    )?;
    push_step_checkpoint(checkpoints, StepCheckpointInput {
        name: "index-replay-evidence",
        request_ref: Some(&replay_verify.receipt_ref),
        receipt_ref: Some(&replay_index.index_ref),
        result_ref: Some(&replay_index.index_ref),
        decision: &replay_index.decision,
        replay_status: "deterministic",
        mandatory: true,
        artifact_refs: std::slice::from_ref(&replay_verify.receipt_ref),
        diagnostics: &[],
        state_root_ref,
    })?;
    debug_assert!(!replay_verify.receipt_ref.is_empty());
    debug_assert!(!replay_index.index_ref.is_empty());
    Ok(ReplayStep {
        replay_verify,
        replay_index,
        replay_index_refs,
    })
}
