#![feature(register_tool)]
#![register_tool(tigerstyle)]
#![allow(
    tigerstyle::non_trait_imports,
    reason = "the integration test names each external type and command at the CLI boundary"
)]

mod worldpromotionsupport;

#[path = "worldpromotioncli/actions.rs"]
mod actions;
#[path = "worldpromotioncli/support.rs"]
mod support;

use molten_core::world_promotion::WorldAttemptOutcome;
use molten_core::world_promotion::WorldAttemptRecord;
use molten_core::world_promotion::WorldReleaseAttemptRef;
use molten_core::world_promotion::WorldReleaseState;
use support::*;
use worldpromotionsupport::*;

#[test]
fn public_promote_command_commits_head_reservations_and_receipt() -> TestResult {
    let temporary = tempfile::tempdir().map_err(|err| fail("temporary root", err))?;
    let root = DirectoryRoot::open(temporary.path()).map_err(|err| fail("state root", err))?;
    root.create_layout().map_err(|err| fail("layout", err))?;
    let policy_ref = WorldHeadPolicyRef::new(reference("policy")).map_err(|err| fail("policy", err))?;
    seed(&root, &policy_ref)?;
    let (signer_hex, request_path, authority_path, closure_path) = fixtures(temporary.path(), &policy_ref)?;
    let stdout = run_promote(temporary.path(), &request_path, &authority_path, &closure_path, &signer_hex)?;
    assert!(stdout.contains("persistence="), "stdout={stdout}");

    let storage = root.namespace(NamespaceKind::Storage).map_err(|err| fail("storage", err))?;
    let store = LocalWorldPromotionStore::open(&storage).map_err(|err| fail("promotion store", err))?;
    assert_eq!(store.list_reservations().map_err(|err| fail("reservations", err))?.len(), 1);
    let branch = WorldBranchId::new("release").map_err(|err| fail("branch", err))?;
    let head = store
        .read_head(&branch)
        .map_err(|err| fail("head", err))?
        .ok_or_else(|| "missing head".to_string())?;
    assert_eq!(head.head.as_str(), reference("candidate"));
    let receipts_path = RelativePath::parse("world-promotion/receipts").map_err(|err| fail("path", err))?;
    let receipts = storage
        .existing_subdir(&receipts_path)
        .map_err(|err| fail("dir", err))?
        .ok_or_else(|| "missing receipt directory".to_string())?;
    assert_eq!(receipts.list_entries().map_err(|err| fail("entries", err))?.len(), 1);
    Ok(())
}

#[test]
fn reconcile_command_classifies_an_interrupted_attempt_once() -> TestResult {
    let temporary = tempfile::tempdir().map_err(|err| fail("temporary root", err))?;
    let root = DirectoryRoot::open(temporary.path()).map_err(|err| fail("state root", err))?;
    root.create_layout().map_err(|err| fail("layout", err))?;
    let policy_ref = WorldHeadPolicyRef::new(reference("policy")).map_err(|err| fail("policy", err))?;
    seed(&root, &policy_ref)?;
    let (signer_hex, request_path, authority_path, closure_path) = fixtures(temporary.path(), &policy_ref)?;
    run_promote(temporary.path(), &request_path, &authority_path, &closure_path, &signer_hex)?;

    let storage = root.namespace(NamespaceKind::Storage).map_err(|err| fail("storage", err))?;
    let (_, attempt_ref) = interrupt_attempt(&storage)?;

    let first = run_reconcile(temporary.path())?;
    assert!(first.contains("recovered_interrupted_attempts=1\n"), "stdout={first}");
    assert!(first.contains(&format!("recovered_attempt={attempt_ref}\n")), "stdout={first}");
    let second = run_reconcile(temporary.path())?;
    assert!(second.contains("recovered_interrupted_attempts=0\n"), "stdout={second}");

    let store = LocalWorldPromotionStore::open(&storage).map_err(|err| fail("promotion store", err))?;
    let attempt = store
        .read_attempt(&attempt_ref)
        .map_err(|err| fail("attempt read", err))?
        .ok_or_else(|| "missing attempt".to_string())?;
    assert_eq!(attempt.state, WorldReleaseState::Uncertain);
    assert_eq!(attempt.outcome, WorldAttemptOutcome::Unknown);
    assert_eq!(
        store.list_reservations().map_err(|err| fail("reservations", err))?[0].state,
        WorldReleaseState::Uncertain
    );
    let receipts_path = RelativePath::parse("world-promotion/receipts").map_err(|err| fail("path", err))?;
    let receipts = storage
        .existing_subdir(&receipts_path)
        .map_err(|err| fail("dir", err))?
        .ok_or_else(|| "missing receipt directory".to_string())?;
    assert_eq!(receipts.list_entries().map_err(|err| fail("entries", err))?.len(), 2);
    Ok(())
}

// r[verify molten.promotion_identity.restart_binding]
// r[verify molten.world_promotion.reconciliation]
#[test]
fn resubmitted_promotion_after_a_lost_result_replays_without_a_second_publication() -> TestResult {
    let promoted = Promoted::new()?;
    let before = promoted.store()?.list_reservations().map_err(|err| fail("reservations", err))?;
    // The caller lost the first result; a new process resubmits the same logical operation.
    let stdout = run_promote(
        promoted.temporary.path(),
        &promoted.request_path,
        &promoted.authority_path,
        &promoted.closure_path,
        &promoted.signer_hex,
    )?;
    assert!(stdout.contains("replayed=true\n"), "stdout={stdout}");
    assert!(stdout.contains("external_effects_completed=false\n"), "stdout={stdout}");
    {
        let store = promoted.store()?;
        assert_eq!(store.list_reservations().map_err(|err| fail("reservations", err))?, before);
        let branch = WorldBranchId::new("release").map_err(|err| fail("branch", err))?;
        let head = store
            .read_head(&branch)
            .map_err(|err| fail("head", err))?
            .ok_or_else(|| "missing head".to_string())?;
        assert_eq!(head.head.as_str(), reference("candidate"));
        assert_eq!(head.generation, 2);
    }

    // A different request under the same logical operation is a conflict, not a new operation.
    let mut conflicting = read(&promoted.request_path)?;
    conflicting["candidate_head"] = serde_json::Value::String(reference("other-candidate"));
    let conflicting_path = promoted.temporary.path().join("conflicting-request.json");
    write(&conflicting_path, conflicting)?;
    let output = run_promote_output(
        promoted.temporary.path(),
        &conflicting_path,
        &promoted.authority_path,
        &promoted.closure_path,
        &promoted.signer_hex,
    )?;
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("promotion identity conflict"), "stderr={stderr}");
    assert_eq!(promoted.store()?.list_reservations().map_err(|err| fail("reservations", err))?, before);
    Ok(())
}
