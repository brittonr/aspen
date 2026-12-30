//! Verification tests for static profile scoping (`live-raft-static-v1` / `live-raft-static-5-v1`),
//! default-denied `live-raft-dynamic-v1` admission, mixed-profile substitution denials, and
//! `(group_id, profile_id, generation)` Multi-Raft routing isolation.

use super::*;

// r[verify molten.consensus.live_raft_static_voter_counts]
// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn static_profiles_stay_scoped_to_three_and_five_while_dynamic_is_default_denied() {
    assert_eq!(
        RaftEngineProfile::from_profile_id(LIVE_RAFT_STATIC_3_PROFILE_ID),
        Some(RaftEngineProfile::Static(StaticVoterCount::Three))
    );
    assert_eq!(
        RaftEngineProfile::from_profile_id(LIVE_RAFT_STATIC_5_PROFILE_ID),
        Some(RaftEngineProfile::Static(StaticVoterCount::Five))
    );
    assert_eq!(RaftEngineProfile::from_profile_id(LIVE_RAFT_DYNAMIC_PROFILE_ID), Some(RaftEngineProfile::Dynamic));
    assert_eq!(RaftEngineProfile::from_profile_id("live-raft-static-4-v1"), None);
    assert_eq!(RaftEngineProfile::from_profile_id("live-raft-dynamic-v2"), None);

    // Default engine registry holds only live-raft-static-v1; static-5 and dynamic are default-denied.
    assert!(RaftEngineProfile::Static(StaticVoterCount::Three).is_in_default_engine_registry());
    assert!(!RaftEngineProfile::Static(StaticVoterCount::Three).is_default_denied_production());
    assert!(!RaftEngineProfile::Static(StaticVoterCount::Five).is_in_default_engine_registry());
    assert!(RaftEngineProfile::Static(StaticVoterCount::Five).is_default_denied_production());
    assert!(!RaftEngineProfile::Dynamic.is_in_default_engine_registry());
    assert!(RaftEngineProfile::Dynamic.is_default_denied_production());

    // Static profiles reject 4/6 voters and mixed counts (5 under 3, 3 under 5).
    let mem_ref = test_ref("membership");
    let four_voter_static = StaticMembership {
        voters: [NODE_A, NODE_B, NODE_C, NODE_D].map(str::to_owned).to_vec(),
        ..membership()
    };
    assert_eq!(
        crate::admission::validate_membership(
            NODE_A,
            four_voter_static,
            &membership_binding(&mem_ref, StaticVoterCount::Three)
        ),
        Err(crate::denial::ReplicaError::VoterCount { required: 3 })
    );
    assert_eq!(
        crate::admission::validate_membership(
            NODE_A,
            five_voter_membership(),
            &membership_binding(&mem_ref, StaticVoterCount::Three)
        ),
        Err(crate::denial::ReplicaError::VoterCount { required: 3 })
    );
    assert_eq!(
        crate::admission::validate_membership(
            NODE_A,
            membership(),
            &membership_binding(&mem_ref, StaticVoterCount::Five)
        ),
        Err(crate::denial::ReplicaError::VoterCount { required: 5 })
    );

    // Dynamic profile admits 4 voters cleanly without relaxing static checks.
    let dyn_four = dynamic_config(1, "dyn-four", &[NODE_A, NODE_B, NODE_C, NODE_D], &[]);
    let dyn_four_ref = dyn_four.config_ref.clone();
    crate::admission::validate_dynamic_profile(&profile(), 4).expect("dynamic 4-voter profile admitted");
    let binding = crate::admission::DynamicMembershipBinding {
        config_ref: &dyn_four_ref,
        config_epoch: 1,
        min_safe_voters: 3,
    };
    let validated =
        crate::admission::validate_dynamic_membership(NODE_A, dyn_four, &binding).expect("dynamic 4-voter membership");
    assert_eq!(validated.voting_count(), 4);
    assert_eq!(validated.quorum_count(), 3);
}

// r[verify molten.consensus.live_raft_static_voter_counts]
// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn static_profiles_deny_dynamic_messages_and_profile_crossover_as_substituted_binding() {
    // Peer profile compatibility check rejects every cross-profile pair.
    for left in RaftEngineProfile::ALL {
        for right in RaftEngineProfile::ALL {
            let result = left.validate_peer_profile(right);
            if left == right {
                assert!(result.is_ok());
            } else {
                assert_eq!(
                    result,
                    Err(crate::denial::ReplicaError::Denied("Raft message uses a substituted group binding"))
                );
            }
        }
    }

    // Static replica rejects DynamicMessage and ProposeConfigChange fail-closed.
    for count in StaticVoterCount::ALL {
        let static_replica = voter_in(NODE_A, count);
        let dyn_env = ReplicaMessageEnvelope {
            group_binding_ref: static_replica.profile.group_binding_ref.clone(),
            service_generation: static_replica.profile.service_generation,
            from: NODE_B.to_owned(),
            to: NODE_A.to_owned(),
            message: Message::RequestVote {
                term: 1,
                candidate_id: NODE_B.to_owned(),
                last_log_index: 0,
                last_log_term: 0,
                config_epoch: 1,
                fencing_epoch: 1,
            },
        };
        let dyn_msg_err = apply_replica_event(&static_replica, ReplicaEvent::DynamicMessage {
            envelope: dyn_env,
            config_entries: Vec::new(),
            snapshot_config: None,
        })
        .expect_err("static replica must deny DynamicMessage");
        assert_eq!(dyn_msg_err, crate::denial::ReplicaError::Denied("Raft message uses a substituted group binding"));

        let reconfig_err = apply_replica_event(&static_replica, ReplicaEvent::ProposeConfigChange {
            request_ref: test_ref("static-reconfig-req"),
            change: crate::reconfig::ConfigChange::AddLearner("node-z".into()),
            config_ref: test_ref("static-reconfig-cfg"),
        })
        .expect_err("static replica must deny ProposeConfigChange");
        assert!(reconfig_err.to_string().contains("static live Raft profile forbids"));
    }
}

// r[verify molten.consensus.live_raft_static_voter_counts]
// r[verify molten.consensus.dynamic_membership_and_multiraft]
#[test]
fn multiraft_routing_keys_enforce_group_profile_and_generation_isolation() {
    assert_eq!(
        crate::multiraft::MultiRaftRoutingKey::new(
            crate::multiraft::MultiRaftGroupId::ControlPlane,
            RaftEngineProfile::Dynamic,
            0
        ),
        Err(crate::multiraft::MultiRaftError::InvalidGeneration {
            group_id: crate::multiraft::MultiRaftGroupId::ControlPlane,
        })
    );
    assert!(matches!(
        crate::multiraft::MultiRaftRoutingKey::from_profile_id(
            crate::multiraft::MultiRaftGroupId::Vault,
            "live-raft-unregistered-v9",
            1
        ),
        Err(crate::multiraft::MultiRaftError::UnknownProfile { .. })
    ));

    let static_key = crate::multiraft::MultiRaftRoutingKey::from_profile_id(
        crate::multiraft::MultiRaftGroupId::Vault,
        LIVE_RAFT_STATIC_3_PROFILE_ID,
        1,
    )
    .expect("static routing key");
    let dynamic_key = crate::multiraft::MultiRaftRoutingKey::from_profile_id(
        crate::multiraft::MultiRaftGroupId::ControlPlane,
        LIVE_RAFT_DYNAMIC_PROFILE_ID,
        2,
    )
    .expect("dynamic routing key");
    assert_eq!(static_key.redb_table_namespace(), "raft:vault:live-raft-static-v1:g1");
    assert_eq!(dynamic_key.redb_table_namespace(), "raft:control-plane:live-raft-dynamic-v1:g2");

    let mut router = crate::multiraft::MultiRaftRouter::new();
    let mut static_prof = profile();
    static_prof.group_binding_ref = test_ref("static-vault-binding");
    let static_state = crate::admission::initial_state(NODE_A.into(), membership(), static_prof, &TestIdentity)
        .expect("static vault state");
    router.register_scoped_group(static_key, static_state, None).expect("register static vault");

    let mut dyn_prof = profile();
    dyn_prof.group_binding_ref = test_ref("dynamic-cp-binding");
    dyn_prof.service_generation = 2;
    let dyn_cfg = dynamic_config(1, "dyn-cp-cfg-1", &[NODE_A, NODE_B, NODE_C], &[]);
    let dyn_state = crate::admission::initial_dynamic_state(
        NODE_A.into(),
        dyn_cfg,
        crate::reconfig::DEFAULT_MIN_SAFE_VOTERS,
        dyn_prof,
        &TestIdentity,
    )
    .expect("dynamic cp state");
    router.register_scoped_group(dynamic_key, dyn_state, None).expect("register dynamic cp");

    // Static group rejects dynamic-profile scoped envelope as ProfileMismatch (substituted binding).
    let crossover_env = crate::multiraft::MultiRaftEnvelope {
        routing_key: crate::multiraft::MultiRaftRoutingKey::new(
            crate::multiraft::MultiRaftGroupId::Vault,
            RaftEngineProfile::Dynamic,
            1,
        )
        .expect("key"),
        envelope: ReplicaMessageEnvelope {
            group_binding_ref: test_ref("static-vault-binding"),
            service_generation: 1,
            from: NODE_B.into(),
            to: NODE_A.into(),
            message: Message::RequestVote {
                term: 1,
                candidate_id: NODE_B.into(),
                last_log_index: 0,
                last_log_term: 0,
                config_epoch: 1,
                fencing_epoch: 1,
            },
        },
    };
    assert_eq!(
        router.route_scoped_envelope(crossover_env, &TestIdentity),
        Err(crate::multiraft::MultiRaftError::ProfileMismatch {
            group_id: crate::multiraft::MultiRaftGroupId::Vault,
            expected_profile: RaftEngineProfile::Static(StaticVoterCount::Three),
            actual_profile: RaftEngineProfile::Dynamic,
        })
    );

    // Dynamic group rejects stale generation envelope fail-closed.
    let stale_gen_env = crate::multiraft::MultiRaftEnvelope {
        routing_key: crate::multiraft::MultiRaftRoutingKey::new(
            crate::multiraft::MultiRaftGroupId::ControlPlane,
            RaftEngineProfile::Dynamic,
            1,
        )
        .expect("stale key"),
        envelope: ReplicaMessageEnvelope {
            group_binding_ref: test_ref("dynamic-cp-binding"),
            service_generation: 1,
            from: NODE_B.into(),
            to: NODE_A.into(),
            message: Message::RequestVote {
                term: 1,
                candidate_id: NODE_B.into(),
                last_log_index: 0,
                last_log_term: 0,
                config_epoch: 1,
                fencing_epoch: 1,
            },
        },
    };
    assert_eq!(
        router.route_scoped_envelope(stale_gen_env, &TestIdentity),
        Err(crate::multiraft::MultiRaftError::GenerationMismatch {
            group_id: crate::multiraft::MultiRaftGroupId::ControlPlane,
            expected_generation: 2,
            actual_generation: 1,
        })
    );

    // Static group refuses dynamic reconfiguration via router.
    assert!(matches!(
        router.propose_config_change(
            crate::multiraft::MultiRaftGroupId::Vault,
            1,
            1,
            crate::reconfig::ConfigChange::AddLearner(NODE_D.into())
        ),
        Err(crate::multiraft::MultiRaftError::StaticProfileForbidsReconfig {
            group_id: crate::multiraft::MultiRaftGroupId::Vault,
            ..
        })
    ));

    // Valid scoped envelope advances only ControlPlane; Vault stays untouched at term 0.
    let valid_dyn_env = crate::multiraft::MultiRaftEnvelope {
        routing_key: dynamic_key,
        envelope: ReplicaMessageEnvelope {
            group_binding_ref: test_ref("dynamic-cp-binding"),
            service_generation: 2,
            from: NODE_B.into(),
            to: NODE_A.into(),
            message: Message::RequestVote {
                term: 4,
                candidate_id: NODE_B.into(),
                last_log_index: 0,
                last_log_term: 0,
                config_epoch: 1,
                fencing_epoch: 1,
            },
        },
    };
    let step = router.route_scoped_envelope(valid_dyn_env, &TestIdentity).expect("valid scoped envelope");
    assert_eq!(step.summary.current_term, 4);
    assert_eq!(router.group_state(crate::multiraft::MultiRaftGroupId::Vault).expect("vault").current_term, 0);
}
