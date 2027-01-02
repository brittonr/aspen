//! The sync copy case: a two-stage artifact-backed job installed in a source registry, copied to a
//! target registry, and admitted there.

use super::*;

struct CopyArtifacts {
    base: crate::objects::ArtifactInstall,
    source_stage: crate::objects::ArtifactInstall,
    stage: crate::objects::ArtifactInstall,
}

pub(crate) struct CopyCase {
    pub(crate) root: std::path::PathBuf,
    pub(crate) source: std::path::PathBuf,
    pub(crate) target: std::path::PathBuf,
    pub(crate) base: crate::objects::ArtifactInstall,
    pub(crate) source_stage: crate::objects::ArtifactInstall,
    pub(crate) stage: crate::objects::ArtifactInstall,
    pub(crate) installed_job: JobInstall,
    pub(crate) request: IoValue,
}

pub(crate) struct CopyFlow {
    pub(crate) sync_ref: String,
    pub(crate) source_gate_ref: String,
    pub(crate) context_ref: String,
    pub(crate) admission: JobAdmissionLoopback,
    pub(crate) admission_ref: String,
}

fn copy_artifacts(source: &FilePath) -> CopyArtifacts {
    let base = install_case_artifact(
        source,
        "schema",
        crate::codec::record("schema", vec![crate::codec::string("base")]),
        Vec::new(),
        crate::codec::FieldLabel("install base"),
    );
    let source_stage = install_case_artifact(
        source,
        "stage",
        builtin_stage_operation_value("source").expect("source stage op"),
        Vec::new(),
        crate::codec::FieldLabel("install source stage"),
    );
    let stage = install_case_artifact(
        source,
        "stage",
        builtin_stage_operation_value("identity").expect("stage op"),
        vec![base.artifact_ref.clone()],
        crate::codec::FieldLabel("install stage"),
    );
    debug_assert_eq!(base.decision, "pass");
    debug_assert_eq!(stage.decision, "pass");
    CopyArtifacts {
        base,
        source_stage,
        stage,
    }
}

pub(crate) fn copy_case() -> CopyCase {
    let root = temp_dir("job-sync");
    let source = root.join("source");
    let target = root.join("target");
    let CopyArtifacts {
        base,
        source_stage,
        stage,
    } = copy_artifacts(&source);
    let source_node = job_node_value(NodeValueInput {
        id: "source",
        kind: "source",
        stage_artifact_ref: Some(&source_stage.artifact_ref),
        input_ports: &[],
        output_ports: &["out".to_string()],
        config: crate::codec::record("source", vec![crate::codec::record("values", vec![crate::codec::sequence(
            vec![crate::codec::string("x")],
        )])]),
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
    .expect("source node");
    let map = job_node_value(NodeValueInput {
        id: "map",
        kind: "map",
        stage_artifact_ref: Some(&stage.artifact_ref),
        input_ports: &["in".to_string()],
        output_ports: &["out".to_string()],
        config: crate::codec::record("op", vec![crate::codec::string("identity")]),
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
    .expect("map node");
    let edge = stream_edge_value(StreamEdge {
        from_node: "source",
        to_node: "map",
    })
    .expect("edge");
    let dag_value = test_dag_value(vec![source_node, map], vec![edge], &["map".to_string()]).expect("dag value");
    let installed_job = install_job_dag(&source, &dag_value).expect("install job");
    let request = job_sync_request_value(SyncRequestValueInput {
        job_ref: &installed_job.job_ref,
        stage_ids: &[],
        target_peer: "peer:loopback",
        policy_refs: &[test_ref("sync-policy")],
        capability_refs: &[test_ref("sync-capability")],
        evidence_refs: &[test_ref("sync-evidence")],
    })
    .expect("sync request");
    debug_assert_eq!(installed_job.decision, "pass");
    debug_assert!(!installed_job.job_ref.is_empty());
    CopyCase {
        root,
        source,
        target,
        base,
        source_stage,
        stage,
        installed_job,
        request,
    }
}

pub(crate) fn assert_copy(case: &CopyCase) -> String {
    let plan = sync_plan_value(&case.source, &case.target, &case.request).expect("sync plan");
    assert!(plan.missing_refs.contains(&case.base.artifact_ref));
    assert!(plan.missing_refs.contains(&case.stage.artifact_ref));
    let denied = sync_loopback(SyncLoopbackInput {
        source_registry: &case.source,
        target_registry: &case.target,
        request_value: &case.request,
        provenance_values: &[],
        build_verification_values: &[],
    })
    .expect("sync without provenance emits deny receipt");
    assert_eq!(denied.decision, "deny");
    assert!(denied.installed_refs.is_empty());
    assert!(denied.diagnostics.iter().any(|diagnostic| diagnostic.contains("missing provenance")));
    assert!(crate::objects::list_entries(&case.target, None).expect("target artifacts").is_empty());
    let sync_provenance = reviewed_provenance_values(&[
        case.base.artifact_ref.clone(),
        case.source_stage.artifact_ref.clone(),
        case.stage.artifact_ref.clone(),
        case.installed_job.artifact_ref.clone(),
    ]);
    let synced = sync_loopback(SyncLoopbackInput {
        source_registry: &case.source,
        target_registry: &case.target,
        request_value: &case.request,
        provenance_values: &sync_provenance,
        build_verification_values: &[],
    })
    .expect("sync loopback");
    assert!(synced.installed_refs.contains(&case.base.artifact_ref));
    assert!(synced.installed_refs.contains(&case.source_stage.artifact_ref));
    assert!(synced.installed_refs.contains(&case.stage.artifact_ref));
    assert_eq!(
        crate::objects::read_artifact(&case.target, &case.base.artifact_ref).expect("target base").value,
        case.base.artifact.value
    );
    let second = sync_loopback(SyncLoopbackInput {
        source_registry: &case.source,
        target_registry: &case.target,
        request_value: &case.request,
        provenance_values: &sync_provenance,
        build_verification_values: &[],
    })
    .expect("sync no-op");
    assert!(second.installed_refs.is_empty());
    assert!(second.already_present_refs.contains(&case.base.artifact_ref));
    assert!(crate::codec::to_text(&second.receipt_value).expect("receipt text").contains("no-execution"));
    crate::codec::canonical_hash(&synced.receipt_value).expect("sync receipt ref")
}

pub(crate) fn passing_flow(case: &CopyCase, sync_ref: String) -> CopyFlow {
    let context_ref = install_job_execute_authority_context(&case.target, &case.installed_job.job_ref);
    let source_gate_ref = install_clean_octet_gate(&case.target);
    let admission_request = job_admission_request_value(AdmissionRequestValueInput {
        job_ref: &case.installed_job.job_ref,
        sync_ref: &sync_ref,
        stage_ids: &[],
        target_peer: "peer:loopback",
        policy_refs: &[test_ref("admit-policy")],
        capability_refs: std::slice::from_ref(&context_ref),
        evidence_refs: &[sync_ref.clone(), source_gate_ref.clone()],
        resource_refs: &[test_ref("resource-1"), test_ref("resource-2")],
    })
    .expect("admission request");
    let admission = admission_loopback(&case.target, &admission_request).expect("admission loopback");
    assert_eq!(admission.plan.decision, "pass");
    assert!(crate::codec::to_text(&admission.receipt_value).expect("admission receipt").contains("no-execution"));
    let admission_ref = crate::codec::canonical_hash(&admission.receipt_value).expect("admission ref");
    CopyFlow {
        sync_ref,
        source_gate_ref,
        context_ref,
        admission,
        admission_ref,
    }
}

/// The passing execution request for a copy flow and its execution loopback on the target.
pub(crate) fn passing_execution(case: &CopyCase, flow: &CopyFlow) -> (IoValue, JobExecutionLoopback) {
    let request = job_execution_request_value(ExecutionRequestValueInput {
        job_ref: &case.installed_job.job_ref,
        admission_ref: &flow.admission_ref,
        stage_ids: &flow.admission.plan.stage_order,
        target_peer: "peer:loopback",
        storage_profile_ref: &test_ref("storage-profile"),
        cache_profile_ref: &test_ref("cache-profile"),
        chunk_profile_ref: &test_ref("chunk-profile"),
        policy_refs: &[test_ref("admit-policy")],
        capability_refs: std::slice::from_ref(&flow.context_ref),
        resource_refs: &[test_ref("resource-1"), test_ref("resource-2")],
    })
    .expect("execution request");
    let execution = execution_loopback(ExecutionLoopbackInput {
        target_registry: &case.target,
        storage_root: &case.root.join("storage"),
        cache_root: &case.root.join("cache"),
        chunk_root: &case.root.join("chunks"),
        admission_receipt_value: &flow.admission.receipt_value,
        request_value: &request,
    })
    .expect("execution loopback");
    debug_assert!(!execution.receipt_ref.is_empty());
    debug_assert_eq!(execution.decision, "pass");
    (request, execution)
}
