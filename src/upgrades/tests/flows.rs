//! Name moves, rollback, structured surfaces, receipt-backed status, and cutover denials.

use super::*;

type UpgradeStore = crate::local_store::UpgradeStoreRoot;

fn name_move_input(session_id: &str, from_ref: String, to_ref: String) -> NameMovePlanInput {
    NameMovePlanInput {
        session_id: session_id.to_string(),
        name: "app/main".to_string(),
        from_ref,
        to_ref,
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
    let import = |value| crate::ledger::import_artifact(&ledger_root, &value).expect("import").artifact_ref;
    let old = import(parse_text("<module \"old\">").expect("old artifact"));
    let new = import(parse_text("<module \"new\">").expect("new artifact"));
    let dependent = import(record("dependent", vec![string(&old), string("uses old")]));
    let plan_value =
        name_move_plan_value(&ledger_root, &name_move_input("session-name-move", old.clone(), new.clone()))
            .expect("plan value");
    let plan = parse_upgrade_plan(&plan_value).expect("parse plan");
    assert!(plan.impact_refs.contains(&old));
    assert!(plan.impact_refs.contains(&dependent));
    let created = create_session(&store, &plan_value).expect("create session");
    assert_eq!(created.receipt.decision, "pass");
    set_name_pointer(&store, "app/main", &old).expect("initial name pointer");
    for task_id in ["compatibility-alias", "transcript-gate", "move-name", "cutover"] {
        let executed = execute_task(&store, &ledger_root, &created.plan.plan_ref, task_id).expect("execute task");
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
    let install = |input| crate::artifacts::install_artifact(&registry_root, &input).expect("install").artifact_ref;
    let old = install(artifact_input("schema", "old", &[]));
    let dependent = install(artifact_input("steel", "dependent", std::slice::from_ref(&old)));
    let new = install(artifact_input("schema", "new", &[]));
    let input = name_move_input("session-registry-impact", old.clone(), new);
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
    let rollback = rollback_task(&store, &created.plan.plan_ref, "migrate").expect("rollback denied receipt");
    assert_eq!(rollback.decision, "deny");
    assert!(text(&rollback.value).contains("not reversible"));
}

#[test]
fn structured_session_artifacts_cover_supported_surfaces() {
    let old = test_ref("surface-old");
    let new = test_ref("surface-new");
    let mut cleanup = surface_task("cleanup", "cleanup", &old, &new);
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
            surface_task("replace-artifact", "replace", &old, &new),
            surface_task("migrate-schema", "schema", &old, &new),
            surface_task("update-policy", "policy", &old, &new),
            surface_task("update-handler-profile", "handler", &old, &new),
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
    let plan_value =
        cutover_plan_value(&test_ref("old"), &test_ref("new"), vec![transcript_task_input("transcript", true)]);
    let created = create_session(&store, &plan_value).expect("create session");
    let fake_status_path =
        crate::migrations::shelf::status_path(&created.plan.session_id, "transcript").expect("status path");
    store
        .root()
        .publish(&fake_status_path, test_ref("fake-checkbox-receipt").as_bytes())
        .expect("write fake status");
    let cutover = execute_task(&store, &root.join("ledger"), &created.plan.plan_ref, "cutover")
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
    let failed_plan = cutover_plan_value(&old, &new, vec![transcript_task_input("transcript", false)]);
    let failed = create_session(&failed_store, &failed_plan).expect("create failed replay plan").plan.plan_ref;
    let replay = execute_task(&failed_store, &ledger_root, &failed, "transcript").expect("execute failed replay");
    assert_eq!(replay.receipt.decision, "deny");
    assert!(text(&replay.receipt.value).contains("transcript-evidence"));
    let cutover = execute_task(&failed_store, &ledger_root, &failed, "cutover").expect("cutover after failed replay");
    assert_eq!(cutover.receipt.decision, "deny");

    let migration_store = UpgradeStore::open(&root.join("incomplete-migration")).expect("upgrade store");
    let mut migrate = surface_task("migrate-storage", "migrate", &old, &test_ref("migration-recipe"));
    migrate.postcondition_refs.clear();
    let migration_plan = cutover_plan_value(&old, &new, vec![transcript_task_input("transcript", true), migrate]);
    let plan_ref = create_session(&migration_store, &migration_plan).expect("create migration plan").plan.plan_ref;
    execute_task(&migration_store, &ledger_root, &plan_ref, "transcript").expect("execute transcript");
    let migrate =
        execute_task(&migration_store, &ledger_root, &plan_ref, "migrate").expect("execute incomplete migration");
    assert_eq!(migrate.receipt.decision, "deny");
    assert!(text(&migrate.receipt.value).contains("migration receipt"));
    let cutover = execute_task(&migration_store, &ledger_root, &plan_ref, "cutover").expect("cutover after migration");
    assert_eq!(cutover.receipt.decision, "deny");
}

#[test]
fn a_task_before_an_incomplete_prior_task_is_refused_without_a_receipt() {
    let root = temp_dir("upgrade-task-order");
    let store = UpgradeStore::open(&root.join("upgrades")).expect("upgrade store");
    let (old, new) = (test_ref("old"), test_ref("new"));
    let tasks = vec![
        transcript_task_input("transcript", true),
        surface_task("update-policy", "policy", &old, &new),
    ];
    let plan_ref = create_session(&store, &cutover_plan_value(&old, &new, tasks))
        .expect("create session")
        .plan
        .plan_ref;
    let refused =
        execute_task(&store, &root.join("ledger"), &plan_ref, "policy").expect_err("policy before transcript");
    assert_eq!(
        refused.to_string(),
        "invalid harness artifact: upgrade task policy cannot run before prior task transcript completes"
    );
    let missing = execute_task(&store, &root.join("ledger"), &plan_ref, "absent").expect_err("unknown task");
    assert_eq!(missing.to_string(), "invalid harness artifact: upgrade plan missing task absent");
}
