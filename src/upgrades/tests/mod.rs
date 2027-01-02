//! Upgrade shell tests: sessions, task execution, drains and the capability-rooted store, run
//! against real stores, ledgers, the artifact registry, and the strict Octet gate fixture.

mod flows;
mod gates;
mod persistence;
mod quiescence;

use std::sync::atomic::*;

use crate::codec::*;
use crate::migrations::*;

type IoValue = preserves::IOValue;
type PathBuf = std::path::PathBuf;

fn test_ref(label: &str) -> String {
    canonical_hash(&record("upgrade-test-ref", vec![string(label)])).expect("test ref")
}

fn source_gate_values() -> Vec<IoValue> {
    vec![crate::quality::synthetic_clean_lint_receipt_for_tests().expect("source gate fixture")]
}

fn temp_dir(name: &str) -> PathBuf {
    crate::test_support::cleanup_stale_temp_dirs();
    static TEMP_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);
    let nonce = TEMP_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("molten-{name}-{}-{nonce}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("remove stale temp dir");
    }
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

struct ArtifactSpec<'a> {
    kind: &'a str,
    label: &'a str,
}

struct SurfaceTaskSpec<'a> {
    kind: &'a str,
    task_id: &'a str,
    from_ref: &'a str,
    to_ref: &'a str,
}

struct RefTransition<'a> {
    old: &'a str,
    new: &'a str,
}

fn artifact_input(spec: ArtifactSpec<'_>, dependency_refs: &[String]) -> crate::objects::ArtifactInstallInput {
    crate::objects::ArtifactInstallInput {
        kind: spec.kind.to_string(),
        payload: record("upgrade-artifact-payload", vec![string(spec.label)]),
        schema_refs: vec![test_ref(&format!("schema-{}", spec.label))],
        dependency_refs: dependency_refs.to_vec(),
        effect_manifest_ref: None,
        policy_refs: vec![test_ref(&format!("policy-{}", spec.label))],
        evidence_refs: vec![test_ref(&format!("evidence-{}", spec.label))],
        installer_ref: test_ref(&format!("installer-{}", spec.label)),
        capability_refs: vec![test_ref(&format!("capability-{}", spec.label))],
    }
}

fn surface_task(spec: SurfaceTaskSpec<'_>) -> UpgradeTaskInput {
    UpgradeTaskInput {
        task_id: spec.task_id.to_string(),
        kind: spec.kind.to_string(),
        subject: spec.task_id.to_string(),
        from_ref: Some(spec.from_ref.to_string()),
        to_ref: Some(spec.to_ref.to_string()),
        precondition_refs: vec![test_ref(&format!("{}-precondition", spec.task_id))],
        postcondition_refs: vec![test_ref(&format!("{}-postcondition", spec.task_id))],
        reversible: !matches!(spec.kind, "cleanup" | "migrate-storage"),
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

fn cutover_plan_value(transition: RefTransition<'_>, mut prior_tasks: Vec<UpgradeTaskInput>) -> IoValue {
    prior_tasks.push(UpgradeTaskInput {
        task_id: "cutover".to_string(),
        kind: "cutover".to_string(),
        subject: "cutover".to_string(),
        from_ref: Some(transition.old.to_string()),
        to_ref: Some(transition.new.to_string()),
        precondition_refs: Vec::new(),
        postcondition_refs: Vec::new(),
        reversible: true,
    });
    let plan = upgrade_plan_value(&UpgradePlanInput {
        session_id: "session-cutover".to_string(),
        reason: "cutover".to_string(),
        summary: "validate cutover gates".to_string(),
        initiator_ref: test_ref("initiator"),
        capability_refs: vec![test_ref("upgrade-capability")],
        affected_refs: vec![transition.old.to_string(), transition.new.to_string()],
        impact_refs: vec![transition.old.to_string()],
        tasks: prior_tasks,
        compatibility: UpgradeCompatibilityWindow {
            old_refs: vec![transition.old.to_string()],
            new_refs: vec![transition.new.to_string()],
            expires_at: None,
            policy_refs: vec![test_ref("compat-policy")],
        },
        rollback_refs: vec![transition.old.to_string()],
        policy_refs: vec![test_ref("upgrade-policy")],
        evidence_refs: vec![test_ref("review-evidence")],
        source_gate_receipt_values: source_gate_values(),
    })
    .expect("cutover plan");
    debug_assert!(!transition.old.is_empty());
    debug_assert!(plan.is_record());
    plan
}

fn text(value: &IoValue) -> String {
    crate::codec::to_text(value).expect("value text")
}
