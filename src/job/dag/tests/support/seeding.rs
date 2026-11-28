//! The worker fixture's records and its seeded source registry: stage artifacts, the job graph, and
//! the reviewed sync to the target registry.

use super::*;

pub(crate) struct WorkerFixture {
    pub(crate) root: std::path::PathBuf,
    pub(crate) source: std::path::PathBuf,
    pub(crate) target: std::path::PathBuf,
    pub(crate) ledger: std::path::PathBuf,
    pub(crate) installed_job: JobInstall,
    pub(crate) admission: JobAdmissionLoopback,
    pub(crate) sync_ref: String,
    pub(crate) admission_ref: String,
    pub(crate) execution_request_ref: String,
    pub(crate) execution_request: IoValue,
    pub(crate) context_ref: String,
    pub(crate) resource_refs: Vec<String>,
    pub(crate) peer_bootstrap_ref: String,
    pub(crate) identity_ref: String,
    pub(crate) evidence_refs: Vec<String>,
    pub(crate) worker_request: IoValue,
    pub(crate) delivery: crate::remote_dataspace::Delivery,
    pub(crate) delivery_log: crate::remote_dataspace::DeliveryLog,
}

pub(crate) struct SeedArtifacts {
    base: crate::artifacts::ArtifactInstall,
    source_stage: crate::artifacts::ArtifactInstall,
    map_stage: crate::artifacts::ArtifactInstall,
}

pub(crate) struct FlowParts {
    pub(crate) context_ref: String,
    pub(crate) resource_refs: Vec<String>,
    pub(crate) admission: JobAdmissionLoopback,
    pub(crate) admission_ref: String,
    pub(crate) execution_request: IoValue,
    pub(crate) execution_request_ref: String,
}

pub(crate) struct RequestParts {
    pub(crate) peer_bootstrap_ref: String,
    pub(crate) identity_ref: String,
    pub(crate) evidence_refs: Vec<String>,
    pub(crate) worker_request: IoValue,
}

pub(crate) fn seed_artifacts(source: &FilePath) -> SeedArtifacts {
    let base = crate::artifacts::install_artifact(source, &crate::artifacts::ArtifactInstallInput {
        kind: "schema".to_string(),
        payload: crate::preserves_rail::record("schema", vec![crate::preserves_rail::string("worker-base")]),
        schema_refs: vec![test_ref("worker-schema")],
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: vec![test_ref("worker-policy")],
        evidence_refs: vec![test_ref("worker-evidence")],
        installer_ref: test_ref("worker-installer"),
        capability_refs: vec![test_ref("worker-capability")],
    })
    .expect("install worker base");
    let source_stage = crate::artifacts::install_artifact(source, &crate::artifacts::ArtifactInstallInput {
        kind: "stage".to_string(),
        payload: builtin_stage_operation_value("source").expect("source operation"),
        schema_refs: vec![test_ref("worker-stage-schema")],
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: vec![test_ref("worker-stage-policy")],
        evidence_refs: vec![test_ref("worker-stage-evidence")],
        installer_ref: test_ref("worker-stage-installer"),
        capability_refs: vec![test_ref("worker-stage-capability")],
    })
    .expect("install worker source stage");
    let map_stage = crate::artifacts::install_artifact(source, &crate::artifacts::ArtifactInstallInput {
        kind: "stage".to_string(),
        payload: builtin_stage_operation_value("identity").expect("identity operation"),
        schema_refs: vec![test_ref("worker-stage-schema")],
        dependency_refs: vec![base.artifact_ref.clone()],
        effect_manifest_ref: None,
        policy_refs: vec![test_ref("worker-stage-policy")],
        evidence_refs: vec![test_ref("worker-stage-evidence")],
        installer_ref: test_ref("worker-stage-installer"),
        capability_refs: vec![test_ref("worker-stage-capability")],
    })
    .expect("install worker map stage");
    SeedArtifacts {
        base,
        source_stage,
        map_stage,
    }
}

pub(crate) fn seed_graph(source: &FilePath, seed: &SeedArtifacts) -> JobInstall {
    let source_node = job_node_value(NodeValueInput {
        id: "source",
        kind: "source",
        stage_artifact_ref: Some(&seed.source_stage.artifact_ref),
        input_ports: &[],
        output_ports: &["out".to_string()],
        config: crate::preserves_rail::record("source", vec![crate::preserves_rail::record("values", vec![
            crate::preserves_rail::sequence(vec![crate::preserves_rail::string("remote-x")]),
        ])]),
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
    .expect("worker source node");
    let map_node = job_node_value(NodeValueInput {
        id: "map",
        kind: "map",
        stage_artifact_ref: Some(&seed.map_stage.artifact_ref),
        input_ports: &["in".to_string()],
        output_ports: &["out".to_string()],
        config: crate::preserves_rail::record("op", vec![crate::preserves_rail::string("identity")]),
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
    .expect("worker map node");
    let edge = stream_edge_value("source", "map").expect("worker edge");
    let dag_value =
        test_dag_value(vec![source_node, map_node], vec![edge], &["map".to_string()]).expect("worker dag value");
    install_job_dag(source, &dag_value).expect("install worker job")
}

pub(crate) fn synced_ref(source: &FilePath, target: &FilePath, installed: &JobInstall, seed: &SeedArtifacts) -> String {
    let sync_request = job_sync_request_value(SyncRequestValueInput {
        job_ref: &installed.job_ref,
        stage_ids: &[],
        target_peer: "peer:b",
        policy_refs: &[test_ref("worker-sync-policy")],
        capability_refs: &[test_ref("worker-sync-capability")],
        evidence_refs: &[test_ref("worker-sync-evidence")],
    })
    .expect("worker sync request");
    let sync_provenance = reviewed_provenance_values(&[
        seed.base.artifact_ref.clone(),
        seed.source_stage.artifact_ref.clone(),
        seed.map_stage.artifact_ref.clone(),
        installed.artifact_ref.clone(),
    ]);
    let synced = sync_loopback(SyncLoopbackInput {
        source_registry: source,
        target_registry: target,
        request_value: &sync_request,
        provenance_values: &sync_provenance,
        build_verification_values: &[],
    })
    .expect("worker sync loopback");
    crate::preserves_rail::canonical_hash(&synced.receipt_value).expect("worker sync ref")
}
