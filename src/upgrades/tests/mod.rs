//! Upgrade shell tests: sessions, task execution, drains and the capability-rooted store, run
//! against real stores, ledgers, the artifact registry, and the strict Octet gate fixture.

mod flows;
mod gates;
mod persistence;
mod quiescence;

use std::sync::atomic::*;

use crate::migrations::*;
use crate::preserves_rail::*;

type IoValue = preserves::IOValue;
type PathBuf = std::path::PathBuf;

fn test_ref(label: &str) -> String {
    canonical_hash(&record("upgrade-test-ref", vec![string(label)])).expect("test ref")
}

fn source_gate_values() -> Vec<IoValue> {
    vec![crate::octet_gate::synthetic_clean_octet_gate_receipt_for_tests().expect("source gate fixture")]
}

fn temp_dir(name: &str) -> PathBuf {
    crate::test_support::cleanup_stale_molten_temp_dirs();
    static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);
    let nonce = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("molten-{name}-{}-{nonce}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("remove stale temp dir");
    }
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn artifact_input(kind: &str, label: &str, dependency_refs: &[String]) -> crate::artifacts::ArtifactInstallInput {
    crate::artifacts::ArtifactInstallInput {
        kind: kind.to_string(),
        payload: record("upgrade-artifact-payload", vec![string(label)]),
        schema_refs: vec![test_ref(&format!("schema-{label}"))],
        dependency_refs: dependency_refs.to_vec(),
        effect_manifest_ref: None,
        policy_refs: vec![test_ref(&format!("policy-{label}"))],
        evidence_refs: vec![test_ref(&format!("evidence-{label}"))],
        installer_ref: test_ref(&format!("installer-{label}")),
        capability_refs: vec![test_ref(&format!("capability-{label}"))],
    }
}

fn surface_task(kind: &str, task_id: &str, from_ref: &str, to_ref: &str) -> UpgradeTaskInput {
    UpgradeTaskInput {
        task_id: task_id.to_string(),
        kind: kind.to_string(),
        subject: task_id.to_string(),
        from_ref: Some(from_ref.to_string()),
        to_ref: Some(to_ref.to_string()),
        precondition_refs: vec![test_ref(&format!("{task_id}-precondition"))],
        postcondition_refs: vec![test_ref(&format!("{task_id}-postcondition"))],
        reversible: !matches!(kind, "cleanup" | "migrate-storage"),
    }
}

fn transcript_task_input(task_id: &str, with_evidence: bool) -> UpgradeTaskInput {
    UpgradeTaskInput {
        task_id: task_id.to_string(),
        kind: "transcript-rerun".to_string(),
        subject: "replay".to_string(),
        from_ref: None,
        to_ref: None,
        precondition_refs: if with_evidence {
            vec![test_ref("replay-pass")]
        } else {
            Vec::new()
        },
        postcondition_refs: Vec::new(),
        reversible: true,
    }
}

fn cutover_plan_value(old: &str, new: &str, mut prior_tasks: Vec<UpgradeTaskInput>) -> IoValue {
    prior_tasks.push(UpgradeTaskInput {
        task_id: "cutover".to_string(),
        kind: "cutover".to_string(),
        subject: "cutover".to_string(),
        from_ref: Some(old.to_string()),
        to_ref: Some(new.to_string()),
        precondition_refs: Vec::new(),
        postcondition_refs: Vec::new(),
        reversible: true,
    });
    upgrade_plan_value(&UpgradePlanInput {
        session_id: "session-cutover".to_string(),
        reason: "cutover".to_string(),
        summary: "validate cutover gates".to_string(),
        initiator_ref: test_ref("initiator"),
        capability_refs: vec![test_ref("upgrade-capability")],
        affected_refs: vec![old.to_string(), new.to_string()],
        impact_refs: vec![old.to_string()],
        tasks: prior_tasks,
        compatibility: UpgradeCompatibilityWindow {
            old_refs: vec![old.to_string()],
            new_refs: vec![new.to_string()],
            expires_at: None,
            policy_refs: vec![test_ref("compat-policy")],
        },
        rollback_refs: vec![old.to_string()],
        policy_refs: vec![test_ref("upgrade-policy")],
        evidence_refs: vec![test_ref("review-evidence")],
        source_gate_receipt_values: source_gate_values(),
    })
    .expect("cutover plan")
}

fn text(value: &IoValue) -> String {
    crate::preserves_rail::to_text(value).expect("value text")
}
