use super::super::*;

pub(in super::super) fn run_gc_workflow(input: GcWorkflowInput<'_>) -> Result<GcRun> {
    let object_ref = dogfood_ref("retention-object")?;
    let requester_ref = dogfood_ref("retention-requester")?;
    let peer_ref = dogfood_ref("retention-peer")?;
    let remote_ref = dogfood_ref("retention-remote-cache")?;
    let remote_refs = vec![remote_ref.clone()];
    let seed = GcSeed {
        root: input.root,
        object_ref: &object_ref,
        requester_ref: &requester_ref,
        peer_ref: &peer_ref,
        remote_ref: &remote_ref,
        remote_refs: &remote_refs,
        object_kind: "chunk",
        class: crate::custody::CLASS_DURABLE_VALUE,
        action: crate::custody::ACTION_DELETE,
    };
    let admissions = gc_admissions(seed)?;
    let flow = gc_flow(input, seed, &admissions.evidence)?;
    let ledger_import_refs = import_gc_values(input.ledger_root, &admissions, &flow)?;
    let (mcp_call, catalog_receipt_ref) = gc_catalog(input.registry_root, input.ledger_root, seed.object_ref)?;
    let bundle_diagnostics = gc_bundle_diagnostics(&flow)?;
    let artifact_refs = gc_artifact_refs(&admissions, &flow, &mcp_call.response_ref, ledger_import_refs);
    debug_assert!(!object_ref.is_empty());
    debug_assert!(!catalog_receipt_ref.is_empty());
    Ok(finish_gc_run(GcFinishInput {
        object_ref,
        flow,
        mcp_call,
        catalog_receipt_ref,
        artifact_refs,
        bundle_diagnostics,
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) struct GcSeed<'a> {
    pub(in super::super) root: &'a Path,
    pub(in super::super) object_ref: &'a str,
    pub(in super::super) requester_ref: &'a str,
    pub(in super::super) peer_ref: &'a str,
    pub(in super::super) remote_ref: &'a str,
    pub(in super::super) remote_refs: &'a [String],
    pub(in super::super) object_kind: &'a str,
    pub(in super::super) class: &'a str,
    pub(in super::super) action: &'a str,
}

pub(in super::super) struct GcAdmissions {
    pub(in super::super) policy: crate::custody::EvidenceAdmission,
    pub(in super::super) authority: crate::custody::EvidenceAdmission,
    pub(in super::super) support: crate::custody::EvidenceAdmission,
    pub(in super::super) index: crate::custody::EvidenceAdmission,
    pub(in super::super) remote_gc: crate::custody::EvidenceAdmission,
    pub(in super::super) clearance: crate::custody::RemoteGcClearance,
    pub(in super::super) evidence: crate::custody::DestructiveEvidence,
}

pub(in super::super) struct GcFlow {
    pub(in super::super) plan: crate::custody::GcPlan,
    pub(in super::super) apply: crate::custody::GcApply,
    pub(in super::super) execution: crate::custody::GcExecutionGate,
    pub(in super::super) audit: crate::custody::GcAudit,
    pub(in super::super) explain: crate::custody::CandidateExplain,
    pub(in super::super) bundle: crate::custody::CandidateBundle,
    pub(in super::super) profile: crate::custody::CandidateBundleProfile,
    pub(in super::super) verify: crate::custody::CandidateBundleVerify,
}

pub(in super::super) struct GcFinishInput {
    pub(in super::super) object_ref: String,
    pub(in super::super) flow: GcFlow,
    pub(in super::super) mcp_call: crate::inventory_api::Call,
    pub(in super::super) catalog_receipt_ref: String,
    pub(in super::super) artifact_refs: Vec<String>,
    pub(in super::super) bundle_diagnostics: Vec<String>,
}

pub(in super::super) fn store_gc_fixture(
    seed: GcSeed<'_>,
    kind: &str,
    label: Context<'_>,
    remote_refs: &[String],
) -> Result<crate::custody::EvidenceAdmission> {
    store_retention_admission_fixture(RetentionAdmissionFixtureInput {
        root: seed.root,
        kind,
        label: label.0,
        requester_ref: seed.requester_ref,
        object_ref: seed.object_ref,
        object_kind: seed.object_kind,
        retention_class: seed.class,
        action: seed.action,
        remote_refs,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) struct JobStackInput<'a> {
    pub(in super::super) state_root: &'a Path,
    pub(in super::super) source: &'a Path,
    pub(in super::super) target: &'a Path,
    pub(in super::super) policy_refs: &'a [String],
    pub(in super::super) capability_refs: &'a [String],
    pub(in super::super) resource_refs: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct JobRun {
    pub(in super::super) execution_request_ref: String,
    pub(in super::super) execution_receipt_ref: String,
    pub(in super::super) decision: String,
    pub(in super::super) diagnostics: Vec<String>,
    pub(in super::super) artifact_refs: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) struct GcWorkflowInput<'a> {
    pub(in super::super) root: &'a Path,
    pub(in super::super) bundle_dir: &'a Path,
    pub(in super::super) ledger_root: &'a Path,
    pub(in super::super) registry_root: &'a Path,
}

pub(in super::super) struct FinishReportInput<'a> {
    pub(in super::super) state_root_ref: &'a str,
    pub(in super::super) shutdown_ref: &'a str,
    pub(in super::super) health_ref: &'a str,
    pub(in super::super) checkpoints: &'a StepCheckpointBuffers,
    pub(in super::super) policy_refs: &'a [String],
    pub(in super::super) capability_refs: &'a [String],
    pub(in super::super) resource_refs: &'a [String],
    pub(in super::super) gate_receipt_refs: &'a [String],
    pub(in super::super) repro_bundle_refs: &'a [String],
}

pub(in super::super) struct InstallStepInput<'a> {
    pub(in super::super) registry_root: &'a Path,
    pub(in super::super) startup_ref: &'a str,
    pub(in super::super) policy_refs: &'a [String],
    pub(in super::super) capability_refs: &'a [String],
    pub(in super::super) state_root_ref: &'a str,
    pub(in super::super) checkpoints: &'a mut StepCheckpointBuffers,
}

pub(in super::super) fn run_job_stack(input: JobStackInput<'_>) -> Result<JobRun> {
    let JobStackInput {
        state_root,
        source,
        target,
        policy_refs,
        capability_refs,
        resource_refs,
    } = input;
    let parts = install_job_parts(source, policy_refs, capability_refs)?;
    let sync_ref = sync_job_stack(JobSyncInput {
        source,
        target,
        parts: &parts,
        policy_refs,
        capability_refs,
    })?;
    let admission = admit_job_stack(JobAdmissionInput {
        target,
        job_ref: &parts.job_ref,
        sync_ref: &sync_ref,
        policy_refs,
        capability_refs,
        resource_refs,
    })?;
    let execution = execute_job_stack(JobExecutionInput {
        state_root,
        target,
        job_ref: &parts.job_ref,
        admission: &admission,
        policy_refs,
        resource_refs,
    })?;
    let mut artifact_refs = vec![
        parts.job_ref,
        sync_ref,
        admission.receipt_ref,
        admission.authority_ref,
        execution.request_ref.clone(),
    ];
    artifact_refs.extend(execution.output_refs);
    debug_assert!(artifact_refs.len() >= 5);
    debug_assert!(!execution.receipt_ref.is_empty());
    Ok(JobRun {
        execution_request_ref: execution.request_ref,
        execution_receipt_ref: execution.receipt_ref,
        decision: execution.decision,
        diagnostics: execution.diagnostics,
        artifact_refs,
    })
}

pub(in super::super) fn record_shutdown_step(input: ShutdownStepInput<'_>) -> Result<ShutdownStep> {
    let shutdown = crate::kernel::node_shutdown_receipt_value(&crate::kernel::ShutdownReceiptValueInput {
        decision: "pass",
        startup_receipt_ref: input.startup_ref,
        adapter_receipts: &input.node_started.adapter_receipts,
        drained_job_refs: std::slice::from_ref(&input.job.execution_receipt_ref),
        index_receipt_refs: &[dogfood_ref("shutdown-index")?],
        diagnostics: &[],
    })?;
    let shutdown_ref = crate::codec::canonical_hash(&shutdown)?;
    let health = crate::kernel::node_restart_health_receipt_value(&crate::kernel::RestartHealthReceiptValueInput {
        startup_receipt: &input.node_started.startup_receipt,
        shutdown_receipt_ref: Some(&shutdown_ref),
        index_receipt_refs: &[dogfood_ref("restart-health-index")?],
        head_refs: &[
            input.installed.artifact_ref.clone(),
            input.job.execution_receipt_ref.clone(),
        ],
        open_job_refs: &[],
        diagnostics: &[],
    })?;
    let health_ref = crate::codec::canonical_hash(&health)?;
    push_step_checkpoint(input.checkpoints, StepCheckpointInput {
        name: "shutdown-node",
        request_ref: Some(input.startup_ref),
        receipt_ref: Some(&shutdown_ref),
        result_ref: Some(&health_ref),
        decision: "pass",
        replay_status: "recorded",
        mandatory: true,
        artifact_refs: std::slice::from_ref(&health_ref),
        diagnostics: &[],
        state_root_ref: input.state_root_ref,
    })?;
    debug_assert!(!shutdown_ref.is_empty());
    debug_assert!(!health_ref.is_empty());
    Ok(ShutdownStep {
        shutdown_ref,
        health_ref,
    })
}

pub(in super::super) fn record_install_step(input: InstallStepInput<'_>) -> Result<crate::objects::ArtifactInstall> {
    let InstallStepInput {
        registry_root,
        startup_ref,
        policy_refs,
        capability_refs,
        state_root_ref,
        checkpoints,
    } = input;
    let installed = crate::objects::install_artifact(registry_root, &crate::objects::ArtifactInstallInput {
        kind: "operator-artifact".to_string(),
        payload: crate::codec::record("dogfood-artifact", vec![crate::codec::string("local-node")]),
        schema_refs: Vec::new(),
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: policy_refs.to_vec(),
        evidence_refs: vec![startup_ref.to_string()],
        installer_ref: capability_refs[0].clone(),
        capability_refs: capability_refs.to_vec(),
    })?;
    push_step_checkpoint(checkpoints, StepCheckpointInput {
        name: "install-artifact",
        request_ref: Some(startup_ref),
        receipt_ref: Some(&crate::codec::canonical_hash(&installed.receipt_value)?),
        result_ref: Some(&installed.artifact_ref),
        decision: &installed.decision,
        replay_status: "deterministic",
        mandatory: true,
        artifact_refs: std::slice::from_ref(&installed.artifact_ref),
        diagnostics: &[],
        state_root_ref,
    })?;
    debug_assert!(!installed.artifact_ref.is_empty());
    debug_assert!(!state_root_ref.is_empty());
    Ok(installed)
}
