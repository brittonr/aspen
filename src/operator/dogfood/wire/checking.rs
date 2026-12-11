use super::super::*;

pub(in super::super) struct ServiceStepInput<'a> {
    pub(in super::super) state_root_ref: &'a str,
    pub(in super::super) checkpoints: &'a mut StepCheckpointBuffers,
}

pub(in super::super) fn record_service_step(input: ServiceStepInput<'_>) -> Result<()> {
    let service_suite = crate::worker_core::two_service_suite_value()?;
    let service_run = crate::worker_core::run_suite_value(&service_suite)?;
    let service_decision = if service_run.lifecycle_receipts.iter().all(service_lifecycle_pass) {
        "pass"
    } else {
        "deny"
    };
    push_step_checkpoint(input.checkpoints, StepCheckpointInput {
        name: "start-service",
        request_ref: Some(&crate::codec::canonical_hash(&service_suite)?),
        receipt_ref: Some(&service_run.report_ref),
        result_ref: Some(&service_run.report_ref),
        decision: service_decision,
        replay_status: "deterministic",
        mandatory: true,
        artifact_refs: &service_run
            .readiness_assertions
            .iter()
            .map(crate::codec::canonical_hash)
            .collect::<Result<Vec<_>>>()?,
        diagnostics: &[],
        state_root_ref: input.state_root_ref,
    })
}

pub(in super::super) struct RemoteStepInput<'a> {
    pub(in super::super) state_root: &'a Path,
    pub(in super::super) state_root_ref: &'a str,
    pub(in super::super) policy_refs: &'a [String],
    pub(in super::super) resource_refs: &'a [String],
    pub(in super::super) checkpoints: &'a mut StepCheckpointBuffers,
}

pub(in super::super) struct RemoteStep {
    pub(in super::super) run: crate::meshspace::TwoPeerHarness,
    pub(in super::super) gate_ref: String,
}

pub(in super::super) fn record_remote_step(input: RemoteStepInput<'_>) -> Result<RemoteStep> {
    let remote = crate::meshspace::two_peer_service_ready_harness(
        &input.state_root.join("remote-dataspace"),
        crate::meshspace::DeliveryEvidence {
            peer_bootstrap_refs: vec![dogfood_ref("remote-peer-bootstrap")?],
            capability_refs: vec![dogfood_ref("remote-capability")?],
            policy_refs: input.policy_refs.to_vec(),
            resource_refs: input.resource_refs.to_vec(),
            authority_refs: vec![dogfood_ref("remote-authority")?],
        },
    )?;
    let gate_ref = crate::codec::canonical_hash(&remote.receipt_value)?;
    push_step_checkpoint(input.checkpoints, StepCheckpointInput {
        name: "publish-remote-assertion",
        request_ref: Some(&remote.delivery_log.log_ref),
        receipt_ref: Some(&gate_ref),
        result_ref: Some(&gate_ref),
        decision: "pass",
        replay_status: "recorded",
        mandatory: true,
        artifact_refs: std::slice::from_ref(&remote.delivery_log.log_ref),
        diagnostics: &[],
        state_root_ref: input.state_root_ref,
    })?;
    Ok(RemoteStep { run: remote, gate_ref })
}

pub(in super::super) struct JobStepInput<'a> {
    pub(in super::super) state_root: &'a Path,
    pub(in super::super) source: &'a Path,
    pub(in super::super) target: &'a Path,
    pub(in super::super) state_root_ref: &'a str,
    pub(in super::super) policy_refs: &'a [String],
    pub(in super::super) capability_refs: &'a [String],
    pub(in super::super) resource_refs: &'a [String],
    pub(in super::super) checkpoints: &'a mut StepCheckpointBuffers,
}

pub(in super::super) fn record_job_step(input: JobStepInput<'_>) -> Result<JobRun> {
    let job = run_job_stack(JobStackInput {
        state_root: input.state_root,
        source: input.source,
        target: input.target,
        policy_refs: input.policy_refs,
        capability_refs: input.capability_refs,
        resource_refs: input.resource_refs,
    })?;
    push_step_checkpoint(input.checkpoints, StepCheckpointInput {
        name: "run-job-dag",
        request_ref: Some(&job.execution_request_ref),
        receipt_ref: Some(&job.execution_receipt_ref),
        result_ref: Some(&job.execution_receipt_ref),
        decision: &job.decision,
        replay_status: "recorded",
        mandatory: true,
        artifact_refs: &job.artifact_refs,
        diagnostics: &job.diagnostics,
        state_root_ref: input.state_root_ref,
    })?;
    Ok(job)
}

pub(in super::super) struct CatalogStepInput<'a> {
    pub(in super::super) ledger_root: &'a Path,
    pub(in super::super) registry_root: &'a Path,
    pub(in super::super) state_root_ref: &'a str,
    pub(in super::super) installed: &'a crate::objects::ArtifactInstall,
    pub(in super::super) remote_gate_value: &'a IoValue,
    pub(in super::super) checkpoints: &'a mut StepCheckpointBuffers,
}

pub(in super::super) fn record_catalog_step(input: CatalogStepInput<'_>) -> Result<String> {
    crate::journal::import_artifact(input.ledger_root, &input.installed.artifact.value)?;
    crate::journal::import_artifact(input.ledger_root, input.remote_gate_value)?;
    let mcp_request =
        crate::inventory_api::mcp_request_value("catalog.list", vec![crate::codec::record("kind", vec![
            crate::codec::string("operator-artifact"),
        ])])?;
    let mcp_call = crate::inventory_api::call(input.registry_root, Some(input.ledger_root), &mcp_request)?;
    let mcp_receipt_ref = crate::codec::canonical_hash(&mcp_call.receipt_value)?;
    push_step_checkpoint(input.checkpoints, StepCheckpointInput {
        name: "query-catalog-mcp",
        request_ref: Some(&mcp_call.request.request_ref),
        receipt_ref: Some(&mcp_receipt_ref),
        result_ref: Some(&mcp_call.response_ref),
        decision: &mcp_call.decision,
        replay_status: "deterministic",
        mandatory: true,
        artifact_refs: std::slice::from_ref(&mcp_call.response_ref),
        diagnostics: &[],
        state_root_ref: input.state_root_ref,
    })?;
    Ok(mcp_receipt_ref)
}

pub(in super::super) struct ReproStepInput<'a> {
    pub(in super::super) state_root_ref: &'a str,
    pub(in super::super) remote_gate_ref: &'a str,
    pub(in super::super) checkpoints: &'a mut StepCheckpointBuffers,
}

pub(in super::super) fn record_repro_steps(input: ReproStepInput<'_>) -> Result<DogfoodRepro> {
    let repro = build_dogfood_repro()?;
    push_step_checkpoint(input.checkpoints, StepCheckpointInput {
        name: "export-redacted-repro",
        request_ref: Some(&repro.report_ref),
        receipt_ref: Some(&repro.verify_ref),
        result_ref: Some(&repro.bundle_ref),
        decision: "pass",
        replay_status: "recorded",
        mandatory: true,
        artifact_refs: &[repro.gate_ref.clone(), repro.bundle_ref.clone()],
        diagnostics: &[],
        state_root_ref: input.state_root_ref,
    })?;
    push_step_checkpoint(input.checkpoints, StepCheckpointInput {
        name: "gate-evidence",
        request_ref: Some(&repro.report_ref),
        receipt_ref: Some(&repro.gate_ref),
        result_ref: Some(&repro.gate_ref),
        decision: "pass",
        replay_status: "deterministic",
        mandatory: true,
        artifact_refs: &[input.remote_gate_ref.to_string()],
        diagnostics: &[],
        state_root_ref: input.state_root_ref,
    })?;
    Ok(repro)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) struct RetentionAdmissionFixtureInput<'a> {
    pub(in super::super) root: &'a Path,
    pub(in super::super) kind: &'a str,
    pub(in super::super) label: &'a str,
    pub(in super::super) requester_ref: &'a str,
    pub(in super::super) object_ref: &'a str,
    pub(in super::super) object_kind: &'a str,
    pub(in super::super) retention_class: &'a str,
    pub(in super::super) action: &'a str,
    pub(in super::super) remote_refs: &'a [String],
}

pub(in super::super) struct JobParts {
    pub(in super::super) job_ref: String,
    pub(in super::super) provenance_values: Vec<IoValue>,
}

pub(in super::super) struct StageArtifacts {
    pub(in super::super) base_ref: String,
    pub(in super::super) source_ref: String,
    pub(in super::super) map_ref: String,
}

pub(in super::super) struct JobSyncInput<'a> {
    pub(in super::super) source: &'a Path,
    pub(in super::super) target: &'a Path,
    pub(in super::super) parts: &'a JobParts,
    pub(in super::super) policy_refs: &'a [String],
    pub(in super::super) capability_refs: &'a [String],
}

pub(in super::super) struct JobAdmissionParts {
    pub(in super::super) authority_ref: String,
    pub(in super::super) receipt_ref: String,
    pub(in super::super) receipt_value: IoValue,
    pub(in super::super) stage_order: Vec<String>,
}

pub(in super::super) struct JobAdmissionInput<'a> {
    pub(in super::super) target: &'a Path,
    pub(in super::super) job_ref: &'a str,
    pub(in super::super) sync_ref: &'a str,
    pub(in super::super) policy_refs: &'a [String],
    pub(in super::super) capability_refs: &'a [String],
    pub(in super::super) resource_refs: &'a [String],
}

pub(in super::super) struct JobExecutionParts {
    pub(in super::super) request_ref: String,
    pub(in super::super) receipt_ref: String,
    pub(in super::super) decision: String,
    pub(in super::super) diagnostics: Vec<String>,
    pub(in super::super) output_refs: Vec<String>,
}

pub(in super::super) struct JobExecutionInput<'a> {
    pub(in super::super) state_root: &'a Path,
    pub(in super::super) target: &'a Path,
    pub(in super::super) job_ref: &'a str,
    pub(in super::super) admission: &'a JobAdmissionParts,
    pub(in super::super) policy_refs: &'a [String],
    pub(in super::super) resource_refs: &'a [String],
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
    Ok(JobRun {
        execution_request_ref: execution.request_ref,
        execution_receipt_ref: execution.receipt_ref,
        decision: execution.decision,
        diagnostics: execution.diagnostics,
        artifact_refs,
    })
}
