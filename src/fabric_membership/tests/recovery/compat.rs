use super::super::*;

/// Rewrites a durable store into the format written before reconciliation records existed.
fn drop_reconciliation_table(root: &crate::local_store::DurableStoreRoot) {
    let path = crate::local_store::Locator::parse("assignments.redb").expect("database locator");
    let file = root.root().open_database_file(&path).expect("existing database");
    let database = redb::Database::builder().create_file(file).expect("raw database");
    let write = database.begin_write().expect("write");
    let table: redb::TableDefinition<&str, &[u8]> =
        redb::TableDefinition::new("fabric-assignment-quarantine-reconciliations-v1");
    assert!(write.delete_table(table).expect("delete table"), "the reconciliation table existed");
    write.commit().expect("commit legacy format");
}

// r[verify molten.fabric_membership.recoverable_pending_and_quarantined_slots]
#[test]
fn legacy_quarantined_record_migrates_only_with_exact_authorization() {
    let (_workspace, root) = assignment_store_root("assignment-legacy-quarantine");
    let mut persistence = crate::fabric_membership::persistence::Redb::open(&root).expect("durable owner");
    let acknowledged = initialize_acknowledged(&mut persistence);
    let mut lifecycle = RecordingLifecycle::default();
    let quarantine = command(&acknowledged, AssignmentCommandKind::Quarantine, "legacy-quarantine");
    let outcome = execute_assignment_command(
        &mut persistence,
        &mut lifecycle,
        &acknowledged,
        &quarantine,
        &authority_snapshot(&acknowledged),
    )
    .expect("quarantine");
    assert!(matches!(outcome, AssignmentExecutionOutcome::Committed(_)));
    drop(persistence);
    drop_reconciliation_table(&root);

    // The old-format store reopens; its quarantined record has no reconciliation and no intent.
    let mut reopened = crate::fabric_membership::persistence::Redb::open(&root).expect("reopen legacy store");
    let quarantined = reopened.current("assignment-a").expect("current").expect("quarantined owner");
    assert_eq!(quarantined.assignment.state, AssignmentState::Quarantined);
    assert_eq!(reopened.inspect_pending("assignment-a").expect("inspect"), None);
    assert_eq!(reopened.quarantine_reconciliation("assignment-a").expect("read"), None);
    let successor = successor_proposal(&quarantined);
    let successor_assignment = propose_assignment(&successor).expect("pure successor");
    let fence = || ObservedFence(Some(enforced_fence(&successor_assignment, FencingEnforcement::QuorumOrdered)));
    let unreconciled = QuarantineClearance {
        quarantined_assignment_ref: quarantined.assignment_ref.clone(),
        reconciliation_ref: test_ref("unrecorded-reconciliation"),
    };
    assert!(reopened.initialize_quarantine_successor(&successor, &unreconciled, &mut fence()).is_err());

    let mut denying = RecordingQuarantineAuthority {
        deny: true,
        ..RecordingQuarantineAuthority::default()
    };
    assert!(reopened.reconcile_legacy_quarantine("assignment-a", &mut denying).is_err());
    let mut misbound = RecordingQuarantineAuthority {
        answer_other_request: true,
        ..RecordingQuarantineAuthority::default()
    };
    assert!(reopened.reconcile_legacy_quarantine("assignment-a", &mut misbound).is_err());
    assert_eq!(
        reopened.quarantine_reconciliation("assignment-a").expect("read"),
        None,
        "failed migration records nothing"
    );

    let mut authority = RecordingQuarantineAuthority::default();
    let migrated = reopened.reconcile_legacy_quarantine("assignment-a", &mut authority).expect("authorized migration");
    let quarantine_transition = quarantined.assignment.transition_refs.last().expect("transition").clone();
    assert_eq!(migrated.basis, QuarantineReconciliationBasis::LegacyRecord {
        transition_ref: quarantine_transition.clone()
    });
    assert_eq!(migrated.quarantined_assignment_ref, quarantined.assignment_ref);
    assert_eq!(authority.requests[0].committed_assignment_ref, quarantined.assignment_ref);
    assert_eq!(migrated.evidence_ref, test_ref(&format!("authorization-{quarantine_transition}")));
    assert!(
        reopened.reconcile_legacy_quarantine("assignment-a", &mut authority).is_err(),
        "migration never overwrites"
    );
    drop(reopened);

    let mut reopened = crate::fabric_membership::persistence::Redb::open(&root).expect("reopen migrated store");
    assert_eq!(reopened.quarantine_reconciliation("assignment-a").expect("read"), Some(migrated.clone()));
    let clearance = QuarantineClearance {
        quarantined_assignment_ref: quarantined.assignment_ref.clone(),
        reconciliation_ref: migrated.reconcile_ref.clone(),
    };
    let admitted = reopened.initialize_quarantine_successor(&successor, &clearance, &mut fence()).expect("successor");
    assert_eq!(reopened.current("assignment-b").expect("successor"), Some(admitted));
}

// r[verify molten.fabric_membership.recoverable_pending_and_quarantined_slots]
#[test]
fn legacy_migration_requires_a_quarantined_record_without_pending_intent() {
    let mut persistence = crate::fabric_membership::persistence::InMemory::default();
    let acknowledged = initialize_acknowledged(&mut persistence);
    let mut authority = RecordingQuarantineAuthority::default();
    assert!(persistence.reconcile_legacy_quarantine("assignment-a", &mut authority).is_err(), "not quarantined");
    let mut uncertain_effect = RecordingLifecycle {
        fail_activate: true,
        ..RecordingLifecycle::default()
    };
    execute_uncertain_activation(&mut persistence, &mut uncertain_effect, &acknowledged, "activate-before-migration");
    assert!(persistence.reconcile_legacy_quarantine("assignment-a", &mut authority).is_err(), "pending intent");
    assert!(authority.requests.is_empty(), "nothing is asked of the authority for an ineligible record");
    assert!(persistence.reconcile_legacy_quarantine("assignment-missing", &mut authority).is_err());
}
