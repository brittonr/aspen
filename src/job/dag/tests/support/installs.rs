//! Registry fixtures: reviewed provenance, a clean Octet gate receipt, a `job:execute` authority
//! context, and generic case artifacts.

use super::*;

pub(crate) fn reviewed_provenance_values(artifact_refs: &[String]) -> Vec<IoValue> {
    artifact_refs
        .iter()
        .map(|artifact_ref| crate::lineage_meta::synthetic_reviewed_record(artifact_ref).expect("reviewed provenance"))
        .collect()
}

pub(crate) fn install_clean_octet_gate(registry: &FilePath) -> String {
    let gate_value = crate::quality::synthetic_clean_lint_receipt_for_tests().expect("clean octet gate fixture");
    let gate_ref = crate::codec::canonical_hash(&gate_value).expect("octet gate ref");
    let install = crate::objects::install_artifact(registry, &crate::objects::ArtifactInstallInput {
        kind: "octet-gate-receipt".to_string(),
        payload: gate_value,
        schema_refs: Vec::new(),
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: vec![test_ref("octet-policy")],
        evidence_refs: vec![test_ref("octet-evidence")],
        installer_ref: test_ref("octet-installer"),
        capability_refs: vec![test_ref("octet-capability")],
    })
    .expect("install octet gate");
    assert_eq!(install.decision, "pass");
    gate_ref
}

pub(crate) fn install_job_execute_authority_context(registry: &FilePath, job_ref: &str) -> String {
    let subject_ref = test_ref("target-peer-subject");
    let context_value = crate::delegation::context_value(crate::delegation::ContextValueInput {
        subject_ref: &subject_ref,
        capabilities: &[crate::delegation::Grant {
            capability: "job:execute".to_string(),
            scope: job_ref.to_string(),
            attenuation: "scoped".to_string(),
        }],
        delegation_refs: &[],
        not_before: None,
        expires_at: None,
        revocation_refs: &[],
        key_refs: &[],
        policy_refs: &[test_ref("authority-policy")],
        evidence_refs: &[test_ref("authority-evidence")],
    })
    .expect("authority context");
    let context_ref = crate::codec::canonical_hash(&context_value).expect("authority context ref");
    let install = crate::objects::install_artifact(registry, &crate::objects::ArtifactInstallInput {
        kind: "authority-context".to_string(),
        payload: context_value,
        schema_refs: Vec::new(),
        dependency_refs: Vec::new(),
        effect_manifest_ref: None,
        policy_refs: vec![test_ref("authority-policy")],
        evidence_refs: vec![test_ref("authority-evidence")],
        installer_ref: test_ref("authority-installer"),
        capability_refs: vec![test_ref("authority-install-capability")],
    })
    .expect("install authority context");
    assert_eq!(install.decision, "pass");
    debug_assert!(!context_ref.is_empty());
    context_ref
}

pub(crate) fn install_case_artifact(
    registry: &FilePath,
    kind: &str,
    payload: IoValue,
    dependency_refs: Vec<String>,
    label: crate::codec::FieldLabel<'_>,
) -> crate::objects::ArtifactInstall {
    crate::objects::install_artifact(registry, &crate::objects::ArtifactInstallInput {
        kind: kind.to_string(),
        payload,
        schema_refs: vec![test_ref("schema")],
        dependency_refs,
        effect_manifest_ref: None,
        policy_refs: vec![test_ref("policy")],
        evidence_refs: vec![test_ref("evidence")],
        installer_ref: test_ref("installer"),
        capability_refs: vec![test_ref("capability")],
    })
    .expect(label.0)
}
