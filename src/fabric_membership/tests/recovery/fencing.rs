use super::super::*;

#[test]
fn canonical_current_identity_binds_optional_refs_history_epoch_and_token() {
    let mut first = crate::fabric_membership::persistence::InMemory::default();
    let baseline = first.initialize(&proposal()).expect("baseline");
    for next in [
        AssignmentProposal {
            durable_state_ref: None,
            ..proposal()
        },
        AssignmentProposal {
            fencing_token: FENCING_TOKEN + 1,
            ..proposal()
        },
        AssignmentProposal {
            assignment_epoch: ASSIGNMENT_EPOCH + 1,
            ..proposal()
        },
        AssignmentProposal {
            node_id: "node-other".to_string(),
            ..proposal()
        },
    ] {
        let mut owner = crate::fabric_membership::persistence::InMemory::default();
        assert_ne!(owner.initialize(&next).expect("changed proposal").assignment_ref, baseline.assignment_ref);
    }
    let reserve = |label: &str| {
        let mut owner = crate::fabric_membership::persistence::InMemory::default();
        let initial = owner.initialize(&proposal()).expect("initial").assignment;
        let transition = apply_assignment_command(&initial, &command(&initial, AssignmentCommandKind::Reserve, label))
            .expect("reserve");
        let intent = owner.record_intent(&initial, &transition).expect("intent");
        owner.commit(&transition, &intent, None).expect("reserve commit");
        owner.current("assignment-a").expect("current").expect("reserved")
    };
    assert_ne!(reserve("history-a").assignment_ref, reserve("history-b").assignment_ref);
    let memory = initialized_memory().current("assignment-a").expect("memory current");
    let (_workspace, root) = assignment_store_root("assignment-canonical-parity");
    let mut durable = crate::fabric_membership::persistence::Redb::open(&root).expect("durable");
    initialize_acknowledged(&mut durable);
    assert_eq!(durable.current("assignment-a").expect("durable current"), memory);
}

#[test]
fn existing_empty_assignment_database_is_not_fresh_history() {
    let (_workspace, root) = assignment_store_root("assignment-empty-existing");
    let path = crate::local_store::Locator::parse("assignments.redb").expect("database locator");
    drop(root.root().create_database_file(&path).expect("empty interrupted database"));
    assert!(crate::fabric_membership::persistence::Redb::open(&root).is_err());
    assert_eq!(
        root.root()
            .open_database_file(&path)
            .expect("retained database")
            .metadata()
            .expect("metadata")
            .len(),
        0
    );
}

#[test]
fn pure_successor_validator_uses_role_slot_not_node_and_requires_exact_released_predecessor() {
    let mut owner = initialized_memory();
    let assignment = acknowledged_assignment();
    let release = apply_assignment_command(
        &assignment,
        &command(&assignment, AssignmentCommandKind::Release, "release-validator"),
    )
    .expect("release");
    let intent = owner.record_intent(&assignment, &release).expect("intent");
    owner.commit(&release, &intent, Some(&test_ref("release-validator-effect"))).expect("released");
    let predecessor = owner.current("assignment-a").expect("current").expect("predecessor");
    let successor = propose_assignment(&successor_proposal(&predecessor)).expect("pure successor");
    assert!(validate_assignment_successor(&predecessor.assignment, &predecessor.assignment_ref, &successor).is_empty());
    let mut wrong_slot = successor.clone();
    wrong_slot.role_id = "different-role".to_string();
    assert!(
        validate_assignment_successor(&predecessor.assignment, &predecessor.assignment_ref, &wrong_slot)
            .contains(&AssignmentIssue::RoleOwnershipMismatch)
    );
    let mut same_id = successor;
    same_id.assignment_id = predecessor.assignment.assignment_id.clone();
    assert!(
        validate_assignment_successor(&predecessor.assignment, &predecessor.assignment_ref, &same_id)
            .contains(&AssignmentIssue::RoleOwnershipMismatch)
    );
}
