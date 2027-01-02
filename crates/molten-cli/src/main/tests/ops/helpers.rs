use crate::tests::*;

pub(in crate::tests) fn retention_args(label: &str) -> RetentionEvidenceArgs {
    RetentionEvidenceArgs {
        requester_ref: Some(test_ref(&format!("retention-requester-{label}"))),
        policy_refs: vec![test_ref(&format!("retention-policy-{label}"))],
        authority_refs: vec![test_ref(&format!("retention-authority-{label}"))],
        evidence_refs: vec![test_ref(&format!("retention-evidence-{label}"))],
        retained_refs: Vec::new(),
        remote_peer_refs: Vec::new(),
        remote_refs: Vec::new(),
        reference_index_refs: Vec::new(),
        remote_gc_refs: Vec::new(),
        remote_clearance_refs: Vec::new(),
        is_reference_index_complete: true,
    }
}

#[derive(Clone, Copy)]
pub(in crate::tests) struct RetentionTestObject<'a> {
    pub(in crate::tests) root: &'a std::path::Path,
    pub(in crate::tests) label: &'a str,
    pub(in crate::tests) object_ref: &'a str,
    pub(in crate::tests) object_kind: &'a str,
    pub(in crate::tests) retention_class: &'a str,
    pub(in crate::tests) action: &'a str,
}

pub(in crate::tests) fn retention_args_for_object(input: RetentionTestObject<'_>) -> RetentionEvidenceArgs {
    let requester_ref = test_ref(&format!("retention-requester-{}", input.label));
    assert!(!requester_ref.is_empty());
    assert!(!input.object_ref.is_empty());
    RetentionEvidenceArgs {
        policy_refs: vec![store_admission(
            input,
            AdmissionKind(molten::custody::ADMISSION_KIND_POLICY),
            &requester_ref,
        )],
        authority_refs: vec![store_admission(
            input,
            AdmissionKind(molten::custody::ADMISSION_KIND_AUTHORITY),
            &requester_ref,
        )],
        evidence_refs: vec![store_admission(
            input,
            AdmissionKind(molten::custody::ADMISSION_KIND_SUPPORTING_EVIDENCE),
            &requester_ref,
        )],
        reference_index_refs: vec![store_admission(
            input,
            AdmissionKind(molten::custody::ADMISSION_KIND_REFERENCE_INDEX),
            &requester_ref,
        )],
        requester_ref: Some(requester_ref),
        retained_refs: Vec::new(),
        remote_peer_refs: Vec::new(),
        remote_refs: Vec::new(),
        remote_gc_refs: Vec::new(),
        remote_clearance_refs: Vec::new(),
        is_reference_index_complete: true,
    }
}

pub(in crate::tests) fn retention_apply_ref(
    input: RetentionTestObject<'_>,
    subsystem: &str,
    retention_args: &RetentionEvidenceArgs,
) -> String {
    let evidence = retention_args.clone().into_retention_evidence();
    let plan = molten::custody::store_gc_plan(molten::custody::GcPlanInput {
        root: input.root,
        subsystem,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
        evidence: &evidence,
    })
    .expect("store CLI retention GC plan");
    molten::custody::apply_gc_plan(molten::custody::GcApplyFromPlanInput {
        root: input.root,
        plan_ref: &plan.plan_ref,
    })
    .expect("apply CLI retention GC plan")
    .apply_ref
}

pub(in crate::tests) struct AdmissionKind<'a>(pub(in crate::tests) &'a str);

pub(in crate::tests) fn store_admission(
    input: RetentionTestObject<'_>,
    kind: AdmissionKind<'_>,
    requester_ref: &str,
) -> String {
    molten::custody::store_evidence_admission(input.root, &molten::custody::EvidenceAdmissionInput {
        kind: kind.0,
        decision: "pass",
        requester_ref,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
        bound_refs: &[test_ref(&format!("{}-{}", kind.0, input.label))],
        retained_refs: &[],
        remote_refs: &[],
        is_reference_index_complete: true,
        is_current: true,
        revoked_refs: &[],
        diagnostics: &[],
    })
    .expect("store cli retention admission")
    .admission_ref
}

pub(in crate::tests) fn only_blob_ref(iroh_store: &std::path::Path) -> String {
    let mut refs = fs::read_dir(iroh_store.join("blobs"))
        .expect("read iroh blobs")
        .map(|entry| {
            let file_name = entry.expect("blob entry").file_name().to_string_lossy().into_owned();
            let hex = file_name
                .strip_prefix("blake3_")
                .and_then(|name| name.strip_suffix(".bin"))
                .expect("blob file name");
            molten::codec::content_ref_from_hex(hex).expect("canonical blob ref")
        })
        .collect::<Vec<_>>();
    refs.sort();
    assert_eq!(refs.len(), 1);
    refs.remove(0)
}

pub(in crate::tests) fn test_ref(label: &str) -> String {
    molten::codec::canonical_hash(&molten::codec::record("test-ref", vec![molten::codec::string(label)]))
        .expect("test ref")
}

pub(in crate::tests) fn install_stage_artifact(registry: &Path, operation: &str) -> String {
    let payload = molten::workload::builtin_stage_operation_value(operation).expect("stage operation");
    let installed = molten::objects::install_artifact(registry, &molten::objects::ArtifactInstallInput {
        kind: "stage".to_string(),
        payload,
        schema_refs: vec![synthetic_ref("job-worker-stage-schema").expect("schema")],
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: vec![synthetic_ref("job-worker-stage-policy").expect("policy")],
        evidence_refs: vec![synthetic_ref("job-worker-stage-evidence").expect("evidence")],
        installer_ref: synthetic_ref("job-worker-stage-installer").expect("installer"),
        capability_refs: vec![synthetic_ref("job-worker-stage-capability").expect("capability")],
    })
    .expect("install stage artifact");
    assert_eq!(installed.decision, "pass");
    installed.artifact_ref
}

pub(in crate::tests) fn install_clean_octet_gate(registry: &Path) -> String {
    let gate_value = molten::quality::synthetic_clean_lint_receipt_for_tests().expect("clean octet gate");
    let gate_ref = canonical_hash(&gate_value).expect("gate ref");
    let installed = molten::objects::install_artifact(registry, &molten::objects::ArtifactInstallInput {
        kind: "octet-gate-receipt".to_string(),
        payload: gate_value,
        schema_refs: Vec::new(),
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: vec![synthetic_ref("job-worker-octet-policy").expect("policy")],
        evidence_refs: vec![synthetic_ref("job-worker-octet-evidence").expect("evidence")],
        installer_ref: synthetic_ref("job-worker-octet-installer").expect("installer"),
        capability_refs: vec![synthetic_ref("job-worker-octet-capability").expect("capability")],
    })
    .expect("install octet gate");
    assert_eq!(installed.decision, "pass");
    gate_ref
}

pub(in crate::tests) fn install_job_execute_authority_context(registry: &Path, job_ref: &str) -> String {
    let subject_ref = synthetic_ref("job-worker-target-subject").expect("subject");
    let context_value = molten::delegation::context_value(molten::delegation::ContextValueInput {
        subject_ref: &subject_ref,
        capabilities: &[molten::delegation::Grant {
            capability: "job:execute".to_string(),
            scope: job_ref.to_string(),
            attenuation: "scoped".to_string(),
        }],
        delegation_refs: &[],
        not_before: None,
        expires_at: None,
        revocation_refs: &[],
        key_refs: &[],
        policy_refs: &[synthetic_ref("job-worker-authority-policy").expect("policy")],
        evidence_refs: &[synthetic_ref("job-worker-authority-evidence").expect("evidence")],
    })
    .expect("authority context");
    let context_ref = canonical_hash(&context_value).expect("authority context ref");
    let installed = molten::objects::install_artifact(registry, &molten::objects::ArtifactInstallInput {
        kind: "authority-context".to_string(),
        payload: context_value,
        schema_refs: Vec::new(),
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: vec![synthetic_ref("job-worker-authority-install-policy").expect("policy")],
        evidence_refs: vec![synthetic_ref("job-worker-authority-install-evidence").expect("evidence")],
        installer_ref: synthetic_ref("job-worker-authority-installer").expect("installer"),
        capability_refs: vec![synthetic_ref("job-worker-authority-install-capability").expect("capability")],
    })
    .expect("install authority context");
    assert_eq!(installed.decision, "pass");
    assert!(!context_ref.is_empty());
    context_ref
}

pub(super) const C5_REF_A: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
pub(super) const C5_REF_B: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
pub(super) const C5_REF_C: &str = "blake3:3333333333333333333333333333333333333333333333333333333333333333";
pub(super) const C5_REF_D: &str = "blake3:4444444444444444444444444444444444444444444444444444444444444444";
pub(super) const C5_NONCE_1: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(super) const C5_NONCE_2: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

pub(super) fn c5_fixture_bundle() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/wasm-component-runtime/producer-tree-handoff/materialization-bundle.json")
}

pub(super) fn c5_dev_up_args(
    root: std::path::PathBuf,
    nodes: u16,
    cluster_id: &str,
    listener: Option<&str>,
) -> crate::cli_dev::args::DevUp {
    crate::cli_dev::args::DevUp {
        root,
        nodes_count: Some(nodes),
        node_ids: Vec::new(),
        cluster_id: String::from(cluster_id),
        listener: listener.map(String::from),
        force: false,
        json: false,
    }
}

pub(super) struct RawToken<'a>(pub(super) &'a str);
pub(super) struct TopologyFile(pub(super) std::path::PathBuf);
pub(super) struct NonceRef<'a>(pub(super) &'a str);

pub(super) fn c5_join_args(
    root: &Path,
    raw: RawToken<'_>,
    node: &str,
    now: u64,
    promote_voter: bool,
) -> crate::cli_cluster::ops::enroll::BoundClusterJoinInput {
    crate::cli_cluster::ops::enroll::BoundClusterJoinInput {
        state_root: root.to_path_buf(),
        raw_token: String::from(raw.0),
        node_id: String::from(node),
        audience: String::from("aspen-prod"),
        target_endpoint: String::from("127.0.0.1:9443"),
        wire_domain: String::from(molten::delegation::isolation::PRODUCTION_TRUST_WIRE_DOMAIN),
        config_epoch: 3,
        cluster_secret_ref: String::from(C5_REF_A),
        now_epoch: now,
        promote_voter,
    }
}

pub(super) fn c5_topo_args(
    topology: TopologyFile,
    state_root: std::path::PathBuf,
    max_topology_bytes: u64,
) -> crate::cli_cluster::ops::args::Init {
    crate::cli_cluster::ops::args::Init {
        topology: Some(topology.0),
        state_root: Some(state_root),
        nodes: Vec::new(),
        max_topology_bytes,
        json: false,
        force: false,
    }
}

pub(super) fn c5_issue_test_token(token_id: &str, nonce: NonceRef<'_>) -> String {
    crate::cli_cluster::ops::enroll::issue_bound_join_token_wire(
        &molten::delegation::nonce_store::BoundJoinTokenIssueInput {
            token_id,
            audience: "aspen-prod",
            target_endpoint: "127.0.0.1:9443",
            role: molten::delegation::nonce_store::BootstrapJoinRole::Learner,
            config_epoch: 3,
            expires_at_epoch: 5_000,
            nonce_blake3: nonce.0,
            issuer_ref: C5_REF_B,
            wire_domain: molten::delegation::isolation::PRODUCTION_TRUST_WIRE_DOMAIN,
            cluster_secret_ref: C5_REF_A,
        },
    )
    .expect("issue bound join token")
}
