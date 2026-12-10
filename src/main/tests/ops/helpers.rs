use crate::tests::*;

pub(in crate::tests) fn retention_cli_args(label: &str) -> RetentionEvidenceArgs {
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
pub(in crate::tests) struct RetentionCliObject<'a> {
    pub(in crate::tests) root: &'a std::path::Path,
    pub(in crate::tests) label: &'a str,
    pub(in crate::tests) object_ref: &'a str,
    pub(in crate::tests) object_kind: &'a str,
    pub(in crate::tests) retention_class: &'a str,
    pub(in crate::tests) action: &'a str,
}

pub(in crate::tests) fn retention_cli_args_for_object(input: RetentionCliObject<'_>) -> RetentionEvidenceArgs {
    let requester_ref = test_ref(&format!("retention-requester-{}", input.label));
    let policy_refs = vec![store_cli_admission(
        input,
        molten::custody::ADMISSION_KIND_POLICY,
        &requester_ref,
    )];
    let authority_refs = vec![store_cli_admission(
        input,
        molten::custody::ADMISSION_KIND_AUTHORITY,
        &requester_ref,
    )];
    let evidence_refs = vec![store_cli_admission(
        input,
        molten::custody::ADMISSION_KIND_SUPPORTING_EVIDENCE,
        &requester_ref,
    )];
    let reference_index_refs = vec![store_cli_admission(
        input,
        molten::custody::ADMISSION_KIND_REFERENCE_INDEX,
        &requester_ref,
    )];
    RetentionEvidenceArgs {
        requester_ref: Some(requester_ref),
        policy_refs,
        authority_refs,
        evidence_refs,
        retained_refs: Vec::new(),
        remote_peer_refs: Vec::new(),
        remote_refs: Vec::new(),
        reference_index_refs,
        remote_gc_refs: Vec::new(),
        remote_clearance_refs: Vec::new(),
        is_reference_index_complete: true,
    }
}

pub(in crate::tests) fn retention_apply_ref(
    input: RetentionCliObject<'_>,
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

pub(in crate::tests) fn store_cli_admission(input: RetentionCliObject<'_>, kind: &str, requester_ref: &str) -> String {
    molten::custody::store_evidence_admission(input.root, &molten::custody::EvidenceAdmissionInput {
        kind,
        decision: "pass",
        requester_ref,
        object_ref: input.object_ref,
        object_kind: input.object_kind,
        retention_class: input.retention_class,
        action: input.action,
        bound_refs: &[test_ref(&format!("{kind}-{}", input.label))],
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

pub(in crate::tests) fn install_cli_stage_artifact(registry: &Path, operation: &str) -> String {
    let payload = molten::workload::builtin_stage_operation_value(operation).expect("stage operation");
    let installed = molten::objects::install_artifact(registry, &molten::objects::ArtifactInstallInput {
        kind: "stage".to_string(),
        payload,
        schema_refs: vec![cli_synthetic_ref("job-worker-stage-schema").expect("schema")],
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: vec![cli_synthetic_ref("job-worker-stage-policy").expect("policy")],
        evidence_refs: vec![cli_synthetic_ref("job-worker-stage-evidence").expect("evidence")],
        installer_ref: cli_synthetic_ref("job-worker-stage-installer").expect("installer"),
        capability_refs: vec![cli_synthetic_ref("job-worker-stage-capability").expect("capability")],
    })
    .expect("install stage artifact");
    assert_eq!(installed.decision, "pass");
    installed.artifact_ref
}

pub(in crate::tests) fn install_cli_clean_octet_gate(registry: &Path) -> String {
    let gate_value = molten::quality::synthetic_clean_octet_gate_receipt_for_tests().expect("clean octet gate");
    let gate_ref = canonical_hash(&gate_value).expect("gate ref");
    let installed = molten::objects::install_artifact(registry, &molten::objects::ArtifactInstallInput {
        kind: "octet-gate-receipt".to_string(),
        payload: gate_value,
        schema_refs: Vec::new(),
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: vec![cli_synthetic_ref("job-worker-octet-policy").expect("policy")],
        evidence_refs: vec![cli_synthetic_ref("job-worker-octet-evidence").expect("evidence")],
        installer_ref: cli_synthetic_ref("job-worker-octet-installer").expect("installer"),
        capability_refs: vec![cli_synthetic_ref("job-worker-octet-capability").expect("capability")],
    })
    .expect("install octet gate");
    assert_eq!(installed.decision, "pass");
    gate_ref
}

pub(in crate::tests) fn install_cli_job_execute_authority_context(registry: &Path, job_ref: &str) -> String {
    let subject_ref = cli_synthetic_ref("job-worker-target-subject").expect("subject");
    let context_value = molten::delegation::context_value(molten::delegation::ContextValueInput {
        subject_ref: &subject_ref,
        capabilities: &[molten::delegation::Capability {
            capability: "job:execute".to_string(),
            scope: job_ref.to_string(),
            attenuation: "scoped".to_string(),
        }],
        delegation_refs: &[],
        not_before: None,
        expires_at: None,
        revocation_refs: &[],
        key_refs: &[],
        policy_refs: &[cli_synthetic_ref("job-worker-authority-policy").expect("policy")],
        evidence_refs: &[cli_synthetic_ref("job-worker-authority-evidence").expect("evidence")],
    })
    .expect("authority context");
    let context_ref = canonical_hash(&context_value).expect("authority context ref");
    let installed = molten::objects::install_artifact(registry, &molten::objects::ArtifactInstallInput {
        kind: "authority-context".to_string(),
        payload: context_value,
        schema_refs: Vec::new(),
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: vec![cli_synthetic_ref("job-worker-authority-install-policy").expect("policy")],
        evidence_refs: vec![cli_synthetic_ref("job-worker-authority-install-evidence").expect("evidence")],
        installer_ref: cli_synthetic_ref("job-worker-authority-installer").expect("installer"),
        capability_refs: vec![cli_synthetic_ref("job-worker-authority-install-capability").expect("capability")],
    })
    .expect("install authority context");
    assert_eq!(installed.decision, "pass");
    context_ref
}
