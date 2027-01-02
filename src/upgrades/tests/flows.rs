//! Name moves, rollback, structured surfaces, receipt-backed status, and cutover denials.

use super::*;

type UpgradeStore = crate::local_store::UpgradeStoreRoot;

struct NameMoveSpec<'a> {
    session_id: &'a str,
    from_ref: String,
    to_ref: String,
}

struct TaskId<'a>(&'a str);

fn exec(
    store: &UpgradeStore,
    ledger_root: &std::path::Path,
    plan_ref: &str,
    task_id: TaskId<'_>,
) -> std::result::Result<UpgradeTaskExecution, crate::failures::Failure> {
    execute_task(store, ledger_root, PlanTaskKey {
        plan_ref,
        task_id: task_id.0,
    })
}

fn name_move_input(spec: NameMoveSpec<'_>) -> NameMovePlanInput {
    NameMovePlanInput {
        session_id: spec.session_id.to_string(),
        name: "app/main".to_string(),
        from_ref: spec.from_ref,
        to_ref: spec.to_ref,
        initiator_ref: test_ref("initiator"),
        capability_refs: vec![test_ref("upgrade-capability")],
        policy_refs: vec![test_ref("upgrade-policy")],
        evidence_refs: vec![test_ref("transcript-pass")],
        source_gate_receipt_values: source_gate_values(),
    }
}

#[test]
fn name_move_session_keeps_artifacts_immutable_and_receipted() {
    let root = temp_dir("upgrade-name-move");
    let ledger_root = root.join("ledger");
    let store = UpgradeStore::open(&root.join("upgrades")).expect("upgrade store");
    let import = |value| crate::journal::import_artifact(&ledger_root, &value).expect("import").artifact_ref;
    let old = import(parse_text("<module \"old\">").expect("old artifact"));
    let new = import(parse_text("<module \"new\">").expect("new artifact"));
    let dependent = import(record("dependent", vec![string(&old), string("uses old")]));
    let plan_value = name_move_plan_value(
        &ledger_root,
        &name_move_input(NameMoveSpec {
            session_id: "session-name-move",
            from_ref: old.clone(),
            to_ref: new.clone(),
        }),
    )
    .expect("plan value");
    let plan = parse_upgrade_plan(&plan_value).expect("parse plan");
    assert!(plan.impact_refs.contains(&old));
    assert!(plan.impact_refs.contains(&dependent));
    let created = create_session(&store, &plan_value).expect("create session");
    assert_eq!(created.receipt.decision, "pass");
    set_name_pointer(&store, NamePointerTarget {
        name: "app/main",
        artifact_ref: &old,
    })
    .expect("initial name pointer");
    for task_id in ["compatibility-alias", "transcript-gate", "move-name", "cutover"] {
        let executed = exec(&store, &ledger_root, &created.plan.plan_ref, TaskId(task_id)).expect("execute task");
        assert_eq!(executed.receipt.decision, "pass", "{task_id}");
    }
    let pointer = read_name_pointer(&store, "app/main").expect("read pointer").expect("pointer exists");
    assert_eq!(pointer.artifact_ref, new);
    let status = status(&store, &created.plan.plan_ref).expect("status");
    assert!(status.remaining_task_ids.is_empty());
    let cleanup_old = cleanup_admission(&store, &ledger_root, &old).expect("cleanup old");
    assert_eq!(cleanup_old.decision, "deny");
}

#[test]
fn registry_backed_name_move_impact_uses_reverse_dependencies() {
    let root = temp_dir("upgrade-registry-impact");
    let registry_root = root.join("registry");
    let install = |kind, label: TaskId<'_>, deps: &[String]| {
        let input = artifact_input(ArtifactSpec { kind, label: label.0 }, deps);
        crate::objects::install_artifact(&registry_root, &input).expect("install").artifact_ref
    };
    let old = install("schema", TaskId("old"), &[]);
    let dependent = install("steel", TaskId("dependent"), std::slice::from_ref(&old));
    let new = install("schema", TaskId("new"), &[]);
    let input = name_move_input(NameMoveSpec {
        session_id: "session-registry-impact",
        from_ref: old.clone(),
        to_ref: new,
    });
    let plan_value = name_move_plan_value_with_registry(Some(&registry_root), &root.join("ledger"), &input)
        .expect("registry impact plan");
    let plan = parse_upgrade_plan(&plan_value).expect("parse plan");
    assert!(plan.impact_refs.contains(&old));
    assert!(plan.impact_refs.contains(&dependent));
}

#[test]
fn rollback_denies_irreversible_storage_migration_claims() {
    let root = temp_dir("upgrade-rollback");
    let store = UpgradeStore::open(&root.join("upgrades")).expect("upgrade store");
    let source_schema = test_ref("schema-v1");
    let recipe = test_ref("migration-recipe");
    let plan_value = upgrade_plan_value(&UpgradePlanInput {
        session_id: "session-storage-migration".to_string(),
        reason: "storage migration".to_string(),
        summary: "migrate durable records".to_string(),
        initiator_ref: test_ref("initiator"),
        capability_refs: vec![test_ref("upgrade-capability")],
        affected_refs: vec![source_schema.clone(), recipe.clone()],
        impact_refs: vec![source_schema.clone()],
        tasks: vec![UpgradeTaskInput {
            task_id: "migrate".to_string(),
            kind: "migrate-storage".to_string(),
            subject: "profiles".to_string(),
            from_ref: Some(source_schema),
            to_ref: Some(recipe),
            precondition_refs: vec![test_ref("storage-migration-policy")],
            postcondition_refs: Vec::new(),
            reversible: false,
        }],
        compatibility: UpgradeCompatibilityWindow {
            old_refs: vec![test_ref("schema-v1-old")],
            new_refs: vec![test_ref("schema-v2-new")],
            expires_at: Some(10),
            policy_refs: vec![test_ref("compat-policy")],
        },
        rollback_refs: Vec::new(),
        policy_refs: vec![test_ref("upgrade-policy")],
        evidence_refs: vec![test_ref("migration-review")],
        source_gate_receipt_values: source_gate_values(),
    })
    .expect("plan value");
    let created = create_session(&store, &plan_value).expect("create session");
    let rollback = rollback_task(&store, PlanTaskKey {
        plan_ref: &created.plan.plan_ref,
        task_id: "migrate",
    })
    .expect("rollback denied receipt");
    assert_eq!(rollback.decision, "deny");
    assert!(text(&rollback.value).contains("not reversible"));
}

#[test]
fn structured_session_artifacts_cover_supported_surfaces() {
    let old = test_ref("surface-old");
    let new = test_ref("surface-new");
    let task = |kind, task_id: TaskId<'_>| {
        surface_task(SurfaceTaskSpec {
            kind,
            task_id: task_id.0,
            from_ref: &old,
            to_ref: &new,
        })
    };
    let mut cleanup = task("cleanup", TaskId("cleanup"));
    cleanup.to_ref = None;
    cleanup.precondition_refs = vec![test_ref("retention-evidence")];
    cleanup.postcondition_refs = vec![test_ref("impact-evidence")];
    let plan_value = upgrade_plan_value(&UpgradePlanInput {
        session_id: "session-structured-surfaces".to_string(),
        reason: "structured surfaces".to_string(),
        summary: "coordinate artifact schema policy handler transcript and cleanup rails".to_string(),
        initiator_ref: test_ref("initiator"),
        capability_refs: vec![test_ref("upgrade-capability")],
        affected_refs: vec![old.clone(), new.clone()],
        impact_refs: vec![old.clone()],
        tasks: vec![
            task("replace-artifact", TaskId("replace")),
            task("migrate-schema", TaskId("schema")),
            task("update-policy", TaskId("policy")),
            task("update-handler-profile", TaskId("handler")),
            cleanup,
        ],
        compatibility: UpgradeCompatibilityWindow {
            old_refs: vec![old.clone()],
            new_refs: vec![new],
            expires_at: None,
            policy_refs: vec![test_ref("compat-policy")],
        },
        rollback_refs: vec![old],
        policy_refs: vec![test_ref("upgrade-policy")],
        evidence_refs: vec![test_ref("review-evidence")],
        source_gate_receipt_values: source_gate_values(),
    })
    .expect("structured surface plan");
    let plan = parse_upgrade_plan(&plan_value).expect("parse structured plan");
    assert!(plan.checks.contains(&"structured-session-surfaces".to_string()));
    assert!(plan.checks.contains(&"external-workflows-not-replaced".to_string()));
}

#[test]
fn task_status_requires_matching_receipt_not_checkbox_metadata() {
    let root = temp_dir("upgrade-status-receipt-backed");
    let store = UpgradeStore::open(&root.join("upgrades")).expect("upgrade store");
    let plan_value = cutover_plan_value(
        RefTransition {
            old: &test_ref("old"),
            new: &test_ref("new"),
        },
        vec![transcript_task_input("transcript", true)],
    );
    let created = create_session(&store, &plan_value).expect("create session");
    let fake_status_path =
        crate::migrations::shelf::status_path(molten_catalog_upgrades_core::migrations::StatusMemberKey {
            session_id: &created.plan.session_id,
            task_id: "transcript",
        })
        .expect("status path");
    store
        .root()
        .publish(&fake_status_path, test_ref("fake-checkbox-receipt").as_bytes())
        .expect("write fake status");
    let cutover = exec(&store, &root.join("ledger"), &created.plan.plan_ref, TaskId("cutover"))
        .expect("cutover denied for fake status");
    assert_eq!(cutover.receipt.decision, "deny");
    assert!(text(&cutover.receipt.value).contains("transcript"));
}

#[test]
fn cutover_denies_failed_replay_and_incomplete_migration_receipts() {
    let root = temp_dir("upgrade-cutover-denials");
    let ledger_root = root.join("ledger");
    let (old, new) = (test_ref("old"), test_ref("new"));
    let failed_store = UpgradeStore::open(&root.join("failed-replay")).expect("upgrade store");
    let failed_plan =
        cutover_plan_value(RefTransition { old: &old, new: &new }, vec![transcript_task_input("transcript", false)]);
    let failed = create_session(&failed_store, &failed_plan).expect("create failed replay plan").plan.plan_ref;
    let replay = exec(&failed_store, &ledger_root, &failed, TaskId("transcript")).expect("execute failed replay");
    assert_eq!(replay.receipt.decision, "deny");
    assert!(text(&replay.receipt.value).contains("transcript-evidence"));
    let cutover = exec(&failed_store, &ledger_root, &failed, TaskId("cutover")).expect("cutover after failed replay");
    assert_eq!(cutover.receipt.decision, "deny");

    let migration_store = UpgradeStore::open(&root.join("incomplete-migration")).expect("upgrade store");
    let recipe = test_ref("migration-recipe");
    let mut migrate = surface_task(SurfaceTaskSpec {
        kind: "migrate-storage",
        task_id: "migrate",
        from_ref: &old,
        to_ref: &recipe,
    });
    migrate.postcondition_refs.clear();
    let migration_plan = cutover_plan_value(RefTransition { old: &old, new: &new }, vec![
        transcript_task_input("transcript", true),
        migrate,
    ]);
    let plan_ref = create_session(&migration_store, &migration_plan).expect("create migration plan").plan.plan_ref;
    exec(&migration_store, &ledger_root, &plan_ref, TaskId("transcript")).expect("execute transcript");
    let migrate =
        exec(&migration_store, &ledger_root, &plan_ref, TaskId("migrate")).expect("execute incomplete migration");
    assert_eq!(migrate.receipt.decision, "deny");
    assert!(text(&migrate.receipt.value).contains("migration receipt"));
    let cutover = exec(&migration_store, &ledger_root, &plan_ref, TaskId("cutover")).expect("cutover after migration");
    assert_eq!(cutover.receipt.decision, "deny");
}

#[test]
fn a_task_before_an_incomplete_prior_task_is_refused_without_a_receipt() {
    let root = temp_dir("upgrade-task-order");
    let store = UpgradeStore::open(&root.join("upgrades")).expect("upgrade store");
    let (old, new) = (test_ref("old"), test_ref("new"));
    let tasks = vec![
        transcript_task_input("transcript", true),
        surface_task(SurfaceTaskSpec {
            kind: "update-policy",
            task_id: "policy",
            from_ref: &old,
            to_ref: &new,
        }),
    ];
    let plan_ref = create_session(&store, &cutover_plan_value(RefTransition { old: &old, new: &new }, tasks))
        .expect("create session")
        .plan
        .plan_ref;
    let refused =
        exec(&store, &root.join("ledger"), &plan_ref, TaskId("policy")).expect_err("policy before transcript");
    assert_eq!(
        refused.to_string(),
        "invalid harness artifact: upgrade task policy cannot run before prior task transcript completes"
    );
    let missing = exec(&store, &root.join("ledger"), &plan_ref, TaskId("absent")).expect_err("unknown task");
    assert_eq!(missing.to_string(), "invalid harness artifact: upgrade plan missing task absent");
}
