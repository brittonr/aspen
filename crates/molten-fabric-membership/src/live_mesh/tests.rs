//! Positive and planted negative verification tests for [`super::LiveRosterSource`].

mod fixtures;

// r[verify molten.fabric_membership.live_liveness_and_epoch_placement]
#[test]
fn crash_detection_commits_raft_epoch_and_reassigns_workloads_without_manual_replace_snapshot() {
    let mut provider = fixtures::build_three_node_provider();

    let initial_decision =
        provider.authorize_placement(&fixtures::two_replica_request(), 1).expect("epoch 1 placement");
    let crate::PlacementOutcome::Planned(initial_plan) = initial_decision.outcome else {
        panic!("expected planned placement at epoch 1");
    };
    let initial_nodes: std::collections::BTreeSet<String> =
        initial_plan.roles.iter().map(|r| r.node_id.clone()).collect();
    assert!(initial_nodes.contains("node-c"));

    // Nodes A and B keep sending authenticated heartbeats at tick 160; node C stops responding!
    for node in ["node-a", "node-b"] {
        let probe = fixtures::signed_probe(node, 160, super::PeerProbeKind::Heartbeat);
        let (obs, proposal) = provider.ingest_probe(&probe, 160).expect("ingest heartbeat");
        assert_eq!(obs.authority_claim, super::AdvisoryAuthorityClaim::NonAuthoritativeAdvisoryOnly);
        assert!(!obs.committed_in_raft);
        assert!(proposal.is_none());
    }

    // Node-c silent for 60 >= 50 ticks -> advisory Unavailable + deterministic Raft proposal.
    let proposals = provider.evaluate_liveness_tick(160).expect("evaluate liveness");
    assert_eq!(proposals.len(), 1);
    let crash_proposal = &proposals[0];
    assert!(matches!(
        &crash_proposal.kind,
        super::EpochTransitionKind::MarkUnavailable { subject_node_id, .. } if subject_node_id == "node-c"
    ));

    // BEFORE Raft commits, advisory observation confers ZERO placement authority.
    assert_eq!(provider.authoritative_epoch().membership_epoch, 1);
    let pre_commit_obs = crate::observe_provider(&mut provider).expect("observe pre-commit");
    assert_eq!(pre_commit_obs.membership.admitted.view.epoch, 1);
    assert!(pre_commit_obs.failures.observations.is_empty());

    // Raft commits epoch 2 with a verified RaftEpochCommitProof.
    let proof = super::RaftEpochCommitProof {
        raft_term: 2,
        raft_log_index: 9,
        raft_commit_receipt_ref: fixtures::blake3_ref("raft-commit-epoch-2"),
        fencing_token: (2_u64 << 32) | 9,
        membership_epoch: crash_proposal.target_membership_epoch,
        placement_epoch: crash_proposal.target_placement_epoch,
        proposal_digest_ref: crash_proposal.proposal_digest_ref.clone(),
    };
    let committed = provider.commit_raft_epoch(crash_proposal, proof, 160).expect("commit raft epoch 2");
    assert_eq!((committed.membership_epoch, committed.placement_epoch), (2, 2));

    let post_commit_obs = crate::observe_provider(&mut provider).expect("observe post-commit");
    assert_eq!(post_commit_obs.membership.admitted.view.epoch, 2);
    assert_eq!(
        post_commit_obs.failures.observations.get("node-c").map(|o| o.class),
        Some(crate::FailureObservationClass::Unavailable)
    );

    let reassigned = provider.authorize_placement(&fixtures::two_replica_request(), 2).expect("epoch 2 placement");
    let crate::PlacementOutcome::Planned(reassigned_plan) = reassigned.outcome else {
        panic!("expected planned placement at epoch 2");
    };
    let selected: std::collections::BTreeSet<String> =
        reassigned_plan.roles.iter().map(|r| r.node_id.clone()).collect();
    assert_eq!(selected, std::collections::BTreeSet::from(["node-a".to_owned(), "node-b".to_owned()]));
}

// r[verify molten.fabric_membership.live_liveness_and_epoch_placement]
#[test]
fn unauthenticated_revoked_and_uncommitted_advisory_observations_are_refused_fail_closed() {
    let mut provider = fixtures::build_three_node_provider();

    // 1. Forged probe with bad auth_tag MUST deny fail-closed without mutating epochs/observations.
    let mut forged = fixtures::signed_probe("node-a", 110, super::PeerProbeKind::SuspectPeer {
        target_node_id: "node-b".to_owned(),
    });
    forged.auth_tag = fixtures::blake3_ref("forged-mac");
    assert!(matches!(
        provider.ingest_probe(&forged, 110),
        Err(super::LiveMeshError::UnauthenticatedProbe { .. })
    ));

    // 2. Unregistered peer emitting forged join intent MUST deny fail-closed.
    let rogue_join = super::sign_peer_probe(super::PeerProbeSignRequest {
        sender_node_id: "rogue-node".to_owned(),
        cluster_scope: "cluster-live".to_owned(),
        membership_epoch_hint: 1,
        observed_at_ticks: 110,
        kind: super::PeerProbeKind::JoinIntent {
            descriptor: fixtures::node_descriptor(fixtures::NodeFixture {
                node_id: "rogue-node",
                zone: "zone-z",
            }),
        },
        credential_ref: fixtures::blake3_ref("cred-rogue"),
        shared_secret: "rogue-secret-material-0000",
    })
    .expect("sign rogue");
    assert!(matches!(
        provider.ingest_probe(&rogue_join, 110),
        Err(super::LiveMeshError::UnauthenticatedProbe { .. })
    ));

    // 3. Revoked peer probe MUST deny fail-closed.
    provider.auth_registry_mut().revoke_peer("node-c");
    let revoked_probe = fixtures::signed_probe("node-c", 115, super::PeerProbeKind::DrainIntent);
    assert!(matches!(provider.ingest_probe(&revoked_probe, 115), Err(super::LiveMeshError::RevokedPeer { .. })));
    assert_eq!(provider.rejected_probe_count(), 3);
    assert_eq!(provider.authoritative_epoch().membership_epoch, 1);
    assert!(provider.advisory_observations().is_empty());

    // 4. Valid authenticated suspect probe produces strictly advisory observation; refuses authority.
    let valid_suspect = fixtures::signed_probe("node-a", 120, super::PeerProbeKind::SuspectPeer {
        target_node_id: "node-b".to_owned(),
    });
    let (advisory, _) = provider.ingest_probe(&valid_suspect, 120).expect("ingest valid suspect");
    assert_eq!(advisory.authority_claim, super::AdvisoryAuthorityClaim::NonAuthoritativeAdvisoryOnly);
    assert!(!advisory.committed_in_raft);
    assert!(matches!(
        provider.authorize_placement_from_advisory(&advisory),
        Err(super::LiveMeshError::UncommittedAdvisoryObservation { .. })
    ));

    // Uncommitted future epoch & invalid zero-term Raft commit proof MUST deny fail-closed.
    assert!(matches!(
        provider.authorize_placement(&fixtures::two_replica_request(), 2),
        Err(super::LiveMeshError::NonMonotonicEpoch {
            current_membership_epoch: 1,
            presented_membership_epoch: 2,
        })
    ));
    let drain_prop = provider
        .ingest_probe(&fixtures::signed_probe("node-b", 125, super::PeerProbeKind::DrainIntent), 125)
        .expect("ingest drain")
        .1
        .expect("drain proposal");
    let bad_proof = super::RaftEpochCommitProof {
        raft_term: 0,
        raft_log_index: 5,
        raft_commit_receipt_ref: fixtures::blake3_ref("bad-commit"),
        fencing_token: 1,
        membership_epoch: 2,
        placement_epoch: 2,
        proposal_digest_ref: drain_prop.proposal_digest_ref.clone(),
    };
    assert!(matches!(
        provider.commit_raft_epoch(&drain_prop, bad_proof, 125),
        Err(super::LiveMeshError::InvalidCommitProof { .. })
    ));
    assert_eq!(provider.authoritative_epoch().membership_epoch, 1);
}
