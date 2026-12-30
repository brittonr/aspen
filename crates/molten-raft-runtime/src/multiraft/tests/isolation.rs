//! Mixed-profile static-vs-dynamic denial and Multi-Raft cross-group / cross-generation
//! isolation tests over shared Redb namespaces.

// r[verify molten.consensus.live_raft_static_voter_counts]
// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn mixed_static_and_dynamic_profile_frames_and_reconfigs_deny_fail_closed() -> Result<(), String> {
    let store = crate::storage::MultiRaftRedbStore::in_memory().map_err(|err| err.to_string())?;
    let mut host = super::super::MultiRaftNodeHost::new(store);

    let static3_cfg = super::static_config(
        molten_raft_core::multiraft::MultiRaftGroupId::ControlPlane,
        molten_raft_core::model::RaftEngineProfile::Static(molten_raft_core::model::StaticVoterCount::Three),
        super::NODE_A,
        &[super::NODE_A, super::NODE_B, super::NODE_C],
    )?;
    let static5_cfg = super::static_config(
        molten_raft_core::multiraft::MultiRaftGroupId::Schedules,
        molten_raft_core::model::RaftEngineProfile::Static(molten_raft_core::model::StaticVoterCount::Five),
        super::NODE_A,
        &[
            super::NODE_A,
            super::NODE_B,
            super::NODE_C,
            super::NODE_D,
            super::NODE_E,
        ],
    )?;
    let dynamic_cfg = super::dynamic_config(
        molten_raft_core::multiraft::MultiRaftGroupId::Dataspace,
        super::NODE_A,
        &[super::NODE_A, super::NODE_B, super::NODE_C],
        &[],
    )?;

    let _ = host.register_group(static3_cfg).map_err(|err| err.to_string())?;
    let _ = host.register_group(static5_cfg).map_err(|err| err.to_string())?;
    let _ = host.register_group(dynamic_cfg).map_err(|err| err.to_string())?;

    // Static groups MUST forbid dynamic reconfiguration fail-closed.
    let reconfig_static = host.propose_reconfig(
        molten_raft_core::multiraft::MultiRaftGroupId::ControlPlane,
        crate::naming::labeled_ref("req", "static-reconfig"),
        molten_raft_core::reconfig::ConfigChange::AddLearner(super::NODE_D.to_owned()),
        &super::auth_for(molten_raft_core::multiraft::MultiRaftGroupId::ControlPlane),
    );
    assert!(matches!(
        reconfig_static,
        Err(super::super::MultiRaftRuntimeError::StaticProfileForbidsDynamicOp {
            group_id: molten_raft_core::multiraft::MultiRaftGroupId::ControlPlane,
            profile: molten_raft_core::model::RaftEngineProfile::Static(
                molten_raft_core::model::StaticVoterCount::Three
            ),
        })
    ));

    // A frame claiming `live-raft-dynamic-v1` delivered to `live-raft-static-v1` MUST deny as
    // a substituted group binding.
    let static3_binding = host
        .group_state(molten_raft_core::multiraft::MultiRaftGroupId::ControlPlane)
        .ok_or("missing static3")?
        .profile
        .group_binding_ref
        .clone();
    let dynamic_key_on_static = molten_raft_core::multiraft::MultiRaftRoutingKey::new(
        molten_raft_core::multiraft::MultiRaftGroupId::ControlPlane,
        molten_raft_core::model::RaftEngineProfile::Dynamic,
        1,
    )
    .map_err(|err| err.to_string())?;
    let spoofed_frame = super::super::ScopedWireFrame {
        routing_key: dynamic_key_on_static,
        envelope: molten_raft_core::model::ReplicaMessageEnvelope {
            group_binding_ref: static3_binding,
            service_generation: 1,
            from: super::NODE_B.to_owned(),
            to: super::NODE_A.to_owned(),
            message: molten_raft_core::model::Message::RequestVote {
                term: 2,
                candidate_id: super::NODE_B.to_owned(),
                last_log_index: 0,
                last_log_term: 0,
                config_epoch: 1,
                fencing_epoch: 1,
            },
        },
        command_payloads: std::collections::BTreeMap::new(),
        config_entries: Vec::new(),
        snapshot_config: None,
        snapshot_bytes: None,
    };
    let denied = host.deliver_scoped_frame(spoofed_frame);
    assert!(matches!(
        denied,
        Err(super::super::MultiRaftRuntimeError::MixedProfileDenied {
            group_id: molten_raft_core::multiraft::MultiRaftGroupId::ControlPlane,
            expected: molten_raft_core::model::RaftEngineProfile::Static(
                molten_raft_core::model::StaticVoterCount::Three
            ),
            actual: molten_raft_core::model::RaftEngineProfile::Dynamic,
        })
    ));

    // Static-5 group MUST also deny a dynamic-profile frame.
    let static5_binding = host
        .group_state(molten_raft_core::multiraft::MultiRaftGroupId::Schedules)
        .ok_or("missing static5")?
        .profile
        .group_binding_ref
        .clone();
    let spoofed_5 = super::super::ScopedWireFrame {
        routing_key: molten_raft_core::multiraft::MultiRaftRoutingKey::new(
            molten_raft_core::multiraft::MultiRaftGroupId::Schedules,
            molten_raft_core::model::RaftEngineProfile::Dynamic,
            1,
        )
        .map_err(|err| err.to_string())?,
        envelope: molten_raft_core::model::ReplicaMessageEnvelope {
            group_binding_ref: static5_binding,
            service_generation: 1,
            from: super::NODE_B.to_owned(),
            to: super::NODE_A.to_owned(),
            message: molten_raft_core::model::Message::RequestVote {
                term: 2,
                candidate_id: super::NODE_B.to_owned(),
                last_log_index: 0,
                last_log_term: 0,
                config_epoch: 1,
                fencing_epoch: 1,
            },
        },
        command_payloads: std::collections::BTreeMap::new(),
        config_entries: Vec::new(),
        snapshot_config: None,
        snapshot_bytes: None,
    };
    assert!(matches!(
        host.deliver_scoped_frame(spoofed_5),
        Err(super::super::MultiRaftRuntimeError::MixedProfileDenied { .. })
    ));
    Ok(())
}

// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn multiraft_groups_isolate_redb_namespaces_state_and_generation_fences() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|err| err.to_string())?;
    let store = crate::storage::MultiRaftRedbStore::open(dir.path()).map_err(|err| err.to_string())?;
    let mut host = super::super::MultiRaftNodeHost::new(store);

    let g1 = molten_raft_core::multiraft::MultiRaftGroupId::ControlPlane;
    let g2 = molten_raft_core::multiraft::MultiRaftGroupId::Vault;
    let _ = host
        .register_group(super::dynamic_config(g1, super::NODE_A, &[super::NODE_A, super::NODE_B, super::NODE_C], &[])?)
        .map_err(|err| err.to_string())?;
    let _ = host
        .register_group(super::dynamic_config(g2, super::NODE_A, &[super::NODE_A, super::NODE_B, super::NODE_C], &[])?)
        .map_err(|err| err.to_string())?;

    // Disjoint Redb namespaces per group.
    let ns1 = host.group_table_namespace(g1).ok_or("missing ns1")?;
    let ns2 = host.group_table_namespace(g2).ok_or("missing ns2")?;
    assert_ne!(ns1, ns2);
    assert_eq!(ns1, "raft:control-plane:live-raft-dynamic-v1:g1");
    assert_eq!(ns2, "raft:vault:live-raft-dynamic-v1:g1");

    // Stepping g1 (election timeout -> PreVote) MUST NOT mutate g2's state or term.
    let timer_g1 = host.group_state(g1).ok_or("missing g1")?.active_election_timer_ref.clone();
    let report = host
        .step_group(g1, molten_raft_core::model::ReplicaEvent::ElectionTimeout { timer_ref: timer_g1 })
        .map_err(|err| err.to_string())?;
    assert!(host.group_state(g1).ok_or("missing g1")?.pre_vote.is_some());
    assert!(host.group_state(g2).ok_or("missing g2")?.pre_vote.is_none());

    // Re-targeting g1's outbound frame onto g2 MUST deny as cross-group frame!
    let mut misdirected = report.outbound_frames.first().ok_or("expected outbound frame")?.clone();
    misdirected.routing_key = molten_raft_core::multiraft::MultiRaftRoutingKey::new(
        g2,
        molten_raft_core::model::RaftEngineProfile::Dynamic,
        1,
    )
    .map_err(|err| err.to_string())?;
    assert!(matches!(
        host.deliver_scoped_frame(misdirected),
        Err(super::super::MultiRaftRuntimeError::CrossGroupFrameDenied {
            expected_group: molten_raft_core::multiraft::MultiRaftGroupId::Vault,
            ..
        })
    ));

    // Stale generation MUST deny fail-closed.
    let mut wrong_gen = report.outbound_frames.first().ok_or("expected outbound frame")?.clone();
    wrong_gen.routing_key = molten_raft_core::multiraft::MultiRaftRoutingKey::new(
        g1,
        molten_raft_core::model::RaftEngineProfile::Dynamic,
        2,
    )
    .map_err(|err| err.to_string())?;
    assert!(matches!(
        host.deliver_scoped_frame(wrong_gen),
        Err(super::super::MultiRaftRuntimeError::CrossGenerationDenied {
            group_id: molten_raft_core::multiraft::MultiRaftGroupId::ControlPlane,
            expected: 1,
            actual: 2,
        })
    ));
    Ok(())
}
