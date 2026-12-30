use alloc::string::ToString;

fn acquire_lease(sm: &mut crate::state_machine::VcsStateMachine, log_index: u64, agent_id: &str, now_tick: u64) -> u64 {
    let acq = sm
        .apply_committed(log_index, 1, crate::state_machine::VcsCommand::AcquireWorkspaceLease {
            workspace_id: "ws-agent-1".to_string(),
            repo: "OnixResearch/aspen".to_string(),
            base_ref: "refs/heads/main".to_string(),
            base_commit: super::digest("base-commit"),
            agent_id: agent_id.to_string(),
            now_tick,
            lease_ttl_ticks: 50,
        })
        .expect("acquire lease");
    match acq.outcome {
        crate::state_machine::VcsApplyOutcome::WorkspaceLeaseAcquired { fence_token, .. } => fence_token,
        other => panic!("unexpected outcome: {other:?}"),
    }
}

fn verify_flush_fencing_and_expiry(sm: &mut crate::state_machine::VcsStateMachine, fence1: u64) {
    let stale_flush = sm
        .apply_committed(2, 1, crate::state_machine::VcsCommand::FlushWorkspaceOverlay {
            workspace_id: "ws-agent-1".to_string(),
            agent_id: "agent-a".to_string(),
            fence_token: 999,
            now_tick: 110,
            delta: crate::state_machine::OverlayDelta::default(),
            new_commit: super::digest("new-commit-1"),
        })
        .expect_err("wrong fence fails");
    assert!(matches!(stale_flush, crate::state_machine::VcsStateError::StaleFenceToken { .. }));

    let expired_flush = sm
        .apply_committed(2, 1, crate::state_machine::VcsCommand::FlushWorkspaceOverlay {
            workspace_id: "ws-agent-1".to_string(),
            agent_id: "agent-a".to_string(),
            fence_token: fence1,
            now_tick: 150,
            delta: crate::state_machine::OverlayDelta::default(),
            new_commit: super::digest("new-commit-1"),
        })
        .expect_err("expired lease fails");
    assert!(matches!(expired_flush, crate::state_machine::VcsStateError::WorkspaceLeaseExpired { .. }));

    let entry = crate::model::VcsTreeEntry::new(
        "src/new.rs".to_string(),
        super::digest("blob-new"),
        crate::model::VcsFileMode::Regular,
        12,
    )
    .expect("entry");
    let mut upserts = alloc::collections::BTreeMap::new();
    upserts.insert(entry.path.clone(), entry);
    let delta = crate::state_machine::OverlayDelta {
        upserts,
        deletes: alloc::collections::BTreeSet::new(),
    };
    sm.apply_committed(2, 1, crate::state_machine::VcsCommand::FlushWorkspaceOverlay {
        workspace_id: "ws-agent-1".to_string(),
        agent_id: "agent-a".to_string(),
        fence_token: fence1,
        now_tick: 120,
        delta,
        new_commit: super::digest("new-commit-1"),
    })
    .expect("valid flush succeeds");
}

fn verify_snapshot_and_reconciliation(sm: &crate::state_machine::VcsStateMachine) {
    let expected_digest = sm.state_digest();
    let json_bytes = sm.encode_snapshot_json().expect("encode json");
    let decoded_json = crate::state_machine::VcsStateMachine::decode_snapshot_json(&json_bytes).expect("decode json");
    assert_eq!(decoded_json, *sm);
    assert_eq!(decoded_json.state_digest(), expected_digest);

    let preserves_bytes = sm.encode_snapshot_preserves().expect("encode preserves");
    let decoded_preserves =
        crate::state_machine::VcsStateMachine::decode_snapshot_preserves(&preserves_bytes).expect("decode preserves");
    assert_eq!(decoded_preserves, *sm);

    let remote = alloc::collections::BTreeSet::from([super::digest("remote-only"), super::digest("blob-new")]);
    let missing = sm.compute_missing_objects(&remote);
    assert!(missing.missing_locally.contains(&super::digest("remote-only")));
    assert!(!missing.missing_locally.contains(&super::digest("blob-new")));
    assert!(missing.missing_remotely.contains(&super::digest("new-commit-1")));
}

#[test]
fn workspace_lease_fencing_expiration_and_snapshot_roundtrip() {
    let mut sm = crate::state_machine::VcsStateMachine::default();
    let fence1 = acquire_lease(&mut sm, 1, "agent-a", 100);
    assert_eq!(fence1, 1);

    verify_flush_fencing_and_expiry(&mut sm, fence1);

    let exp = sm
        .apply_committed(3, 1, crate::state_machine::VcsCommand::ExpireWorkspaceLeases { now_tick: 200 })
        .expect("expire leases");
    assert!(matches!(
        exp.outcome,
        crate::state_machine::VcsApplyOutcome::WorkspaceLeasesExpired { ref expired_workspace_ids }
            if expired_workspace_ids == &alloc::vec!["ws-agent-1".to_string()]
    ));

    let fence2 = acquire_lease(&mut sm, 4, "agent-b", 205);
    assert_eq!(fence2, 2);

    verify_snapshot_and_reconciliation(&sm);
}

#[test]
fn acquire_workspace_lease_rejects_ttl_overflow() {
    let mut sm = crate::state_machine::VcsStateMachine::default();
    let err = sm
        .apply_committed(1, 1, crate::state_machine::VcsCommand::AcquireWorkspaceLease {
            workspace_id: "ws-overflow".to_string(),
            repo: "OnixResearch/aspen".to_string(),
            base_ref: "refs/heads/main".to_string(),
            base_commit: super::digest("base-commit"),
            agent_id: "agent-a".to_string(),
            now_tick: u64::MAX,
            lease_ttl_ticks: 1,
        })
        .expect_err("expires_at_tick overflow must fail closed");
    assert!(matches!(
        err,
        crate::state_machine::VcsStateError::ArithmeticOverflow { ref field } if field == "expires_at_tick"
    ));
}
