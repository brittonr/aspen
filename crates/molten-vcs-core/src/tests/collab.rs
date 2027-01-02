use alloc::string::ToString;

#[test]
fn multi_host_concurrent_jj_ops_diverge_and_converge_deterministically() {
    let mut sm = crate::state_machine::RepositoryStateMachine::default();
    let op_base = super::digest("jj-op-base");
    let op_host_a = super::digest("jj-op-host-a");
    let op_host_b = super::digest("jj-op-host-b");
    let op_merge = super::digest("jj-op-merge");

    sm.apply_committed(
        crate::state_machine::LogPosition { log_index: 1, term: 1 },
        crate::state_machine::RepositoryCommand::AppendJjOp {
            repo: "OnixResearch/aspen".to_string(),
            op_id: op_base.clone(),
            parent_ops: alloc::vec![],
            view_digest: super::digest("view-0"),
            working_copy_commit: super::digest("wc-0"),
            origin_node: "britton-desktop".to_string(),
        },
    )
    .expect("base op");
    assert_eq!(sm.jj_op_heads("OnixResearch/aspen"), alloc::collections::BTreeSet::from([op_base.clone()]));

    sm.apply_committed(
        crate::state_machine::LogPosition { log_index: 2, term: 1 },
        crate::state_machine::RepositoryCommand::AppendJjOp {
            repo: "OnixResearch/aspen".to_string(),
            op_id: op_host_a.clone(),
            parent_ops: alloc::vec![op_base.clone()],
            view_digest: super::digest("view-a"),
            working_copy_commit: super::digest("wc-a"),
            origin_node: "aspen1".to_string(),
        },
    )
    .expect("host a op");
    sm.apply_committed(
        crate::state_machine::LogPosition { log_index: 3, term: 1 },
        crate::state_machine::RepositoryCommand::AppendJjOp {
            repo: "OnixResearch/aspen".to_string(),
            op_id: op_host_b.clone(),
            parent_ops: alloc::vec![op_base],
            view_digest: super::digest("view-b"),
            working_copy_commit: super::digest("wc-b"),
            origin_node: "aspen2".to_string(),
        },
    )
    .expect("host b op");

    assert_eq!(
        sm.jj_op_heads("OnixResearch/aspen"),
        alloc::collections::BTreeSet::from([op_host_a.clone(), op_host_b.clone()])
    );

    sm.apply_committed(
        crate::state_machine::LogPosition { log_index: 4, term: 1 },
        crate::state_machine::RepositoryCommand::AppendJjOp {
            repo: "OnixResearch/aspen".to_string(),
            op_id: op_merge.clone(),
            parent_ops: alloc::vec![op_host_a, op_host_b],
            view_digest: super::digest("view-merge"),
            working_copy_commit: super::digest("wc-merge"),
            origin_node: "britton-desktop".to_string(),
        },
    )
    .expect("merge op");
    assert_eq!(sm.jj_op_heads("OnixResearch/aspen"), alloc::collections::BTreeSet::from([op_merge]));
}

#[test]
fn multi_actor_cob_ping_pong_succeeds_and_stale_epoch_fails_closed() {
    let mut sm = crate::state_machine::RepositoryStateMachine::default();
    let payload1 = r#"{"status":"open","title":"Fix sync"}"#.to_string();
    let payload2 = r#"{"status":"review","assignee":"delegate"}"#.to_string();
    let payload3 = r#"{"status":"merged","verified":true}"#.to_string();

    sm.apply_committed(
        crate::state_machine::LogPosition { log_index: 1, term: 1 },
        crate::state_machine::RepositoryCommand::UpsertCob {
            repo: "OnixResearch/aspen".to_string(),
            cob_type: "cairn.change".to_string(),
            object_id: "chg-100x".to_string(),
            actor_id: "creator-node".to_string(),
            expected_epoch: 0,
            payload_digest: crate::model::ContentDigest::of_bytes(payload1.as_bytes()),
            payload_json: payload1,
        },
    )
    .expect("epoch 0 -> 1");

    sm.apply_committed(
        crate::state_machine::LogPosition { log_index: 2, term: 1 },
        crate::state_machine::RepositoryCommand::UpsertCob {
            repo: "OnixResearch/aspen".to_string(),
            cob_type: "cairn.change".to_string(),
            object_id: "chg-100x".to_string(),
            actor_id: "delegate-node".to_string(),
            expected_epoch: 1,
            payload_digest: crate::model::ContentDigest::of_bytes(payload2.as_bytes()),
            payload_json: payload2.clone(),
        },
    )
    .expect("epoch 1 -> 2");

    let stale_err = sm
        .apply_committed(
            crate::state_machine::LogPosition { log_index: 3, term: 1 },
            crate::state_machine::RepositoryCommand::UpsertCob {
                repo: "OnixResearch/aspen".to_string(),
                cob_type: "cairn.change".to_string(),
                object_id: "chg-100x".to_string(),
                actor_id: "stale-actor".to_string(),
                expected_epoch: 1,
                payload_digest: crate::model::ContentDigest::of_bytes(payload2.as_bytes()),
                payload_json: payload2,
            },
        )
        .expect_err("stale epoch rejected");
    assert!(matches!(stale_err, crate::state_machine::StateError::CobEpochMismatch {
        expected: 1,
        actual: 2,
        ..
    }));

    let receipt = sm
        .apply_committed(
            crate::state_machine::LogPosition { log_index: 3, term: 1 },
            crate::state_machine::RepositoryCommand::UpsertCob {
                repo: "OnixResearch/aspen".to_string(),
                cob_type: "cairn.change".to_string(),
                object_id: "chg-100x".to_string(),
                actor_id: "creator-node".to_string(),
                expected_epoch: 2,
                payload_digest: crate::model::ContentDigest::of_bytes(payload3.as_bytes()),
                payload_json: payload3,
            },
        )
        .expect("epoch 2 -> 3");
    assert!(matches!(receipt.outcome, crate::state_machine::ApplyOutcome::CobUpserted { new_epoch: 3, .. }));
}

#[test]
fn append_jj_op_rejects_self_parent_cycle() {
    let mut sm = crate::state_machine::RepositoryStateMachine::default();
    let op_id = super::digest("jj-self-cycle");
    let err = sm
        .apply_committed(
            crate::state_machine::LogPosition { log_index: 1, term: 1 },
            crate::state_machine::RepositoryCommand::AppendJjOp {
                repo: "OnixResearch/aspen".to_string(),
                op_id: op_id.clone(),
                parent_ops: alloc::vec![op_id.clone()],
                view_digest: super::digest("view-0"),
                working_copy_commit: super::digest("wc-0"),
                origin_node: "aspen1".to_string(),
            },
        )
        .expect_err("self-parent jj op must be rejected");
    assert!(matches!(
        err,
        crate::state_machine::StateError::SelfParentJjOp { op_id: ref rejected, .. } if *rejected == op_id
    ));
}
