//! Deterministic Multi-Raft group isolation tests (`crate::multiraft`).

use super::*;

fn group_state(group_tag: &str) -> crate::denial::Result<ReplicaState> {
    let mut prof = profile();
    prof.group_binding_ref = test_ref(&format!("group-binding-{group_tag}"));
    prof.profile_ref = test_ref(&format!("profile-{group_tag}"));
    let cfg = crate::reconfig::MembershipConfig {
        config_epoch: 1,
        config_ref: test_ref(&format!("membership-{group_tag}")),
        voters: ["node-a", "node-b", "node-c"].into_iter().map(str::to_owned).collect(),
        witnesses: std::collections::BTreeSet::new(),
        learners: std::collections::BTreeSet::new(),
    };
    crate::admission::initial_dynamic_state(
        "node-a".into(),
        cfg,
        crate::reconfig::DEFAULT_MIN_SAFE_VOTERS,
        prof,
        &TestIdentity,
    )
}

fn assert_schedules_kiln_and_isolation(router: &mut crate::multiraft::GroupRouter) {
    // Advance Schedules independently to term 7 via RequestVote.
    let sched_binding = router
        .group_state(crate::multiraft::ConsensusGroupId::Schedules)
        .expect("schedules state")
        .profile
        .group_binding_ref
        .clone();
    let sched_step = router
        .route_event(
            crate::multiraft::ConsensusGroupId::Schedules,
            ReplicaEvent::Message {
                envelope: ReplicaMessageEnvelope {
                    group_binding_ref: sched_binding,
                    service_generation: 1,
                    from: "node-c".into(),
                    to: "node-a".into(),
                    message: Message::RequestVote {
                        term: 7,
                        candidate_id: "node-c".into(),
                        last_log_index: 0,
                        last_log_term: 0,
                        config_epoch: 1,
                        fencing_epoch: 1,
                    },
                },
            },
            &TestIdentity,
        )
        .expect("schedules vote");
    assert_eq!(sched_step.summary.current_term, 7);

    // Reconfigure KilnFleet membership independently without affecting any other group.
    router
        .propose_config_change(
            crate::multiraft::ConsensusGroupId::KilnFleet,
            LogPosition { index: 1, term: 1 },
            crate::reconfig::ConfigChange::AddLearner("node-d".into()),
        )
        .expect("kiln-fleet add learner");
    router
        .commit_config_change(crate::multiraft::ConsensusGroupId::KilnFleet, 1)
        .expect("kiln-fleet commit");

    // Verify complete isolation across all 6 groups.
    let summaries = router.summaries();
    assert_eq!(summaries[&crate::multiraft::ConsensusGroupId::ControlPlane].current_term, 0);
    assert_eq!(summaries[&crate::multiraft::ConsensusGroupId::ControlPlane].commit_index, 0);
    assert_eq!(summaries[&crate::multiraft::ConsensusGroupId::ControlPlane].config_epoch, 1);

    assert_eq!(summaries[&crate::multiraft::ConsensusGroupId::Vault].current_term, 3);
    assert_eq!(summaries[&crate::multiraft::ConsensusGroupId::Vault].commit_index, 1);
    assert_eq!(summaries[&crate::multiraft::ConsensusGroupId::Vault].last_log_index, 1);

    assert_eq!(summaries[&crate::multiraft::ConsensusGroupId::Schedules].current_term, 7);
    assert_eq!(summaries[&crate::multiraft::ConsensusGroupId::Schedules].commit_index, 0);

    assert_eq!(summaries[&crate::multiraft::ConsensusGroupId::Dataspace].current_term, 0);
    assert_eq!(summaries[&crate::multiraft::ConsensusGroupId::KilnFleet].config_epoch, 2);
    assert_eq!(summaries[&crate::multiraft::ConsensusGroupId::Custom(42)].current_term, 0);
}

fn register_six_groups() -> crate::multiraft::GroupRouter {
    let mut router = crate::multiraft::GroupRouter::new();
    let groups = [
        (crate::multiraft::ConsensusGroupId::ControlPlane, "control-plane"),
        (crate::multiraft::ConsensusGroupId::Vault, "vault"),
        (crate::multiraft::ConsensusGroupId::Schedules, "schedules"),
        (crate::multiraft::ConsensusGroupId::Dataspace, "dataspace"),
        (crate::multiraft::ConsensusGroupId::KilnFleet, "kiln-fleet"),
        (crate::multiraft::ConsensusGroupId::Custom(42), "custom-42"),
    ];
    for (group_id, tag) in groups {
        let dyn_mem = crate::reconfig::DynamicMembershipState::new_ha(
            ["node-a".to_string(), "node-b".to_string(), "node-c".to_string()],
            [],
            [],
        )
        .expect("ha membership");
        router
            .register_group(group_id, group_state(tag).expect("initial group state"), Some(dyn_mem))
            .expect("register group");
    }
    assert_eq!(router.group_count(), 6);
    assert_eq!(router.group_ids().len(), 6);
    router
}

#[test]
fn multiraft_router_isolates_terms_logs_envelopes_and_reconfig_across_groups() {
    let mut router = register_six_groups();
    assert_eq!(router.group_count(), 6);
    assert_eq!(crate::multiraft::ConsensusGroupId::Custom(42).as_label(), "custom:42");

    // Duplicate group registration or duplicate binding_ref MUST fail.
    assert_eq!(
        router.register_group(
            crate::multiraft::ConsensusGroupId::Vault,
            group_state("vault-dup").expect("vault-dup state"),
            None,
        ),
        Err(crate::multiraft::GroupRouterError::DuplicateGroup(crate::multiraft::ConsensusGroupId::Vault))
    );
    assert!(matches!(
        router.register_group(
            crate::multiraft::ConsensusGroupId::Custom(99),
            group_state("vault").expect("vault state"),
            None,
        ),
        Err(crate::multiraft::GroupRouterError::DuplicateGroupBindingRef { .. })
    ));

    // Advance Vault to term 3 and commit log entry 1 via AppendEntries routed through route_envelope.
    let vault_binding = router
        .group_state(crate::multiraft::ConsensusGroupId::Vault)
        .expect("vault state")
        .profile
        .group_binding_ref
        .clone();
    let vault_entry = ReplicatedEntry {
        index: 1,
        term: 3,
        request_ref: test_ref("vault-req-1"),
        command_ref: test_ref("vault-cmd-1"),
        command_schema_ref: test_ref("vault-schema-1"),
    };
    let vault_envelope = ReplicaMessageEnvelope {
        group_binding_ref: vault_binding,
        service_generation: 1,
        from: "node-b".into(),
        to: "node-a".into(),
        message: Message::AppendEntries {
            term: 3,
            leader_id: "node-b".into(),
            prev_log_index: 0,
            prev_log_term: 0,
            entries: vec![vault_entry],
            leader_commit: 1,
            config_epoch: 1,
            fencing_epoch: 1,
        },
    };

    // Routing Vault's envelope explicitly to ControlPlane MUST be rejected (zero cross-group bleed).
    let mismatch = router
        .route_event(
            crate::multiraft::ConsensusGroupId::ControlPlane,
            ReplicaEvent::Message {
                envelope: vault_envelope.clone(),
            },
            &TestIdentity,
        )
        .expect_err("cross-group envelope must be rejected");
    assert!(matches!(mismatch, crate::multiraft::GroupRouterError::GroupBindingMismatch {
        group_id: crate::multiraft::ConsensusGroupId::ControlPlane,
        ..
    }));

    // Auto-routing delivers the envelope strictly to Vault.
    let step = router.route_envelope(vault_envelope, &TestIdentity).expect("vault envelope routed");
    assert_eq!(step.group_id, crate::multiraft::ConsensusGroupId::Vault);
    assert_eq!(step.summary.current_term, 3);
    assert_eq!(step.summary.commit_index, 1);
    assert_eq!(step.summary.last_log_index, 1);

    assert_schedules_kiln_and_isolation(&mut router);
}
