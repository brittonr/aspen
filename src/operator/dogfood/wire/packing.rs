use super::super::*;

pub(in super::super) fn install_job_parts(
    source: &Path,
    policy_refs: &[String],
    capability_refs: &[String],
) -> Result<JobParts> {
    let stages = install_stage_artifacts(source, policy_refs, capability_refs)?;
    let dag = job_graph_value(&stages, policy_refs)?;
    let installed = crate::workload::install_job_dag(source, &dag)?;
    let provenance_refs = vec![
        stages.base_ref,
        stages.source_ref,
        stages.map_ref,
        installed.artifact_ref,
    ];
    Ok(JobParts {
        job_ref: installed.job_ref,
        provenance_values: provenance_values(&provenance_refs)?,
    })
}

pub(in super::super) fn install_stage_artifacts(
    source: &Path,
    policy_refs: &[String],
    capability_refs: &[String],
) -> Result<StageArtifacts> {
    let base = crate::objects::install_artifact(source, &crate::objects::ArtifactInstallInput {
        kind: "schema".to_string(),
        payload: crate::codec::record("schema", vec![crate::codec::string("dogfood-job-base")]),
        schema_refs: vec![dogfood_ref("job-schema")?],
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: policy_refs.to_vec(),
        evidence_refs: vec![dogfood_ref("job-evidence")?],
        installer_ref: dogfood_ref("job-installer")?,
        capability_refs: capability_refs.to_vec(),
    })?;
    let source_stage = crate::objects::install_artifact(source, &crate::objects::ArtifactInstallInput {
        kind: "stage".to_string(),
        payload: crate::workload::builtin_stage_operation_value("source")?,
        schema_refs: vec![dogfood_ref("job-stage-schema")?],
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: policy_refs.to_vec(),
        evidence_refs: vec![dogfood_ref("job-stage-evidence")?],
        installer_ref: dogfood_ref("job-stage-installer")?,
        capability_refs: capability_refs.to_vec(),
    })?;
    let map_stage = crate::objects::install_artifact(source, &crate::objects::ArtifactInstallInput {
        kind: "stage".to_string(),
        payload: crate::workload::builtin_stage_operation_value("identity")?,
        schema_refs: vec![dogfood_ref("job-stage-schema")?],
        dependency_refs: vec![base.artifact_ref.clone()],
        effect_manifest_ref: None,
        policy_refs: policy_refs.to_vec(),
        evidence_refs: vec![dogfood_ref("job-stage-evidence")?],
        installer_ref: dogfood_ref("job-stage-installer")?,
        capability_refs: capability_refs.to_vec(),
    })?;
    Ok(StageArtifacts {
        base_ref: base.artifact_ref,
        source_ref: source_stage.artifact_ref,
        map_ref: map_stage.artifact_ref,
    })
}

pub(in super::super) fn job_graph_value(stages: &StageArtifacts, policy_refs: &[String]) -> Result<IoValue> {
    let source_node = crate::workload::job_node_value(crate::workload::NodeValueInput {
        id: "source",
        kind: "source",
        stage_artifact_ref: Some(&stages.source_ref),
        input_ports: &[],
        output_ports: &["out".to_string()],
        config: crate::codec::record("source", vec![crate::codec::record("values", vec![crate::codec::sequence(
            vec![crate::codec::string("dogfood-job")],
        )])]),
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })?;
    let map_node = crate::workload::job_node_value(crate::workload::NodeValueInput {
        id: "map",
        kind: "map",
        stage_artifact_ref: Some(&stages.map_ref),
        input_ports: &["in".to_string()],
        output_ports: &["out".to_string()],
        config: crate::codec::record("op", vec![crate::codec::string("identity")]),
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })?;
    let edge = crate::workload::job_edge_value(crate::workload::EdgeValueInput {
        from_node: "source",
        from_port: "out",
        to_node: "map",
        to_port: "in",
        schema_ref: None,
        partitioning: "single",
        materialization: "stream",
    })?;
    crate::workload::job_dag_value(crate::workload::DagValueInput {
        nodes: vec![source_node, map_node],
        edges: vec![edge],
        output_roots: &["map".to_string()],
        schema_refs: &[],
        effect_manifest_refs: &[],
        policy_refs,
        evidence_refs: std::slice::from_ref(&stages.base_ref),
    })
}

pub(in super::super) fn provenance_values(artifact_refs: &[String]) -> Result<Vec<IoValue>> {
    let mut values = Vec::with_capacity(artifact_refs.len());
    for artifact_ref in artifact_refs {
        values.push_limited_value(
            crate::lineage_meta::synthetic_reviewed_record(artifact_ref)?,
            MAX_OPERATOR_REFS,
            "dogfood sync provenance",
        )?;
    }
    Ok(values)
}

pub(in super::super) fn sync_job_stack(input: JobSyncInput<'_>) -> Result<String> {
    let sync_request = crate::workload::job_sync_request_value(crate::workload::SyncRequestValueInput {
        job_ref: &input.parts.job_ref,
        stage_ids: &[],
        target_peer: "peer:dogfood",
        policy_refs: input.policy_refs,
        capability_refs: input.capability_refs,
        evidence_refs: &[dogfood_ref("job-sync-evidence")?],
    })?;
    let sync = crate::workload::sync_loopback(crate::workload::SyncLoopbackInput {
        source_registry: input.source,
        target_registry: input.target,
        request_value: &sync_request,
        provenance_values: &input.parts.provenance_values,
        build_verification_values: &[],
    })?;
    crate::codec::canonical_hash(&sync.receipt_value)
}

pub(in super::super) fn admit_job_stack(input: JobAdmissionInput<'_>) -> Result<JobAdmissionParts> {
    let authority_ref =
        install_job_execute_authority_context(input.target, input.job_ref, input.policy_refs, input.capability_refs)?;
    let fixture_gate = dogfood_fixture_gate()?;
    let admission_request =
        crate::workload::job_admission_request_value(crate::workload::AdmissionRequestValueInput {
            job_ref: input.job_ref,
            sync_ref: input.sync_ref,
            stage_ids: &[],
            target_peer: "peer:dogfood",
            policy_refs: input.policy_refs,
            capability_refs: std::slice::from_ref(&authority_ref),
            evidence_refs: &[input.sync_ref.to_string(), fixture_gate.gate_ref().to_string()],
            resource_refs: input.resource_refs,
        })?;
    let admission = crate::workload::admission_loopback_with_unqualified_fixture_gate(
        input.target,
        &admission_request,
        &fixture_gate,
    )?;
    Ok(JobAdmissionParts {
        authority_ref,
        receipt_ref: crate::codec::canonical_hash(&admission.receipt_value)?,
        receipt_value: admission.receipt_value,
        stage_order: admission.plan.stage_order,
    })
}

pub(in super::super) fn execute_job_stack(input: JobExecutionInput<'_>) -> Result<JobExecutionParts> {
    let execution_request =
        crate::workload::job_execution_request_value(crate::workload::ExecutionRequestValueInput {
            job_ref: input.job_ref,
            admission_ref: &input.admission.receipt_ref,
            stage_ids: &input.admission.stage_order,
            target_peer: "peer:dogfood",
            storage_profile_ref: &dogfood_ref("job-storage-profile")?,
            cache_profile_ref: &dogfood_ref("job-cache-profile")?,
            chunk_profile_ref: &dogfood_ref("job-chunk-profile")?,
            policy_refs: input.policy_refs,
            capability_refs: std::slice::from_ref(&input.admission.authority_ref),
            resource_refs: input.resource_refs,
        })?;
    let request_ref = crate::codec::canonical_hash(&execution_request)?;
    let execution = crate::workload::execution_loopback(crate::workload::ExecutionLoopbackInput {
        target_registry: input.target,
        storage_root: &input.state_root.join("job-storage"),
        cache_root: &input.state_root.join("job-cache"),
        chunk_root: &input.state_root.join("job-chunks"),
        admission_receipt_value: &input.admission.receipt_value,
        request_value: &execution_request,
    })?;
    let mut output_refs = Vec::new();
    if let Some(run) = execution.run.as_ref() {
        output_refs.extend(run.output_refs.iter().cloned());
    }
    Ok(JobExecutionParts {
        request_ref,
        receipt_ref: execution.receipt_ref,
        decision: execution.decision,
        diagnostics: execution.diagnostics,
        output_refs,
    })
}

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
    label: &str,
    remote_refs: &[String],
) -> Result<crate::custody::EvidenceAdmission> {
    store_retention_admission_fixture(RetentionAdmissionFixtureInput {
        root: seed.root,
        kind,
        label,
        requester_ref: seed.requester_ref,
        object_ref: seed.object_ref,
        object_kind: seed.object_kind,
        retention_class: seed.class,
        action: seed.action,
        remote_refs,
    })
}
