//! C3 (`unify-live-fabric-control-and-data-plane`) Phase 5 positive and planted-negative
//! integration tests for live `LiveRosterSource` crash detection, Raft-committed epoch
//! placement reassignment, and fail-closed refusal of unauthenticated probes, revoked peers,
//! uncommitted advisory observations, and invalid commit proofs.

// r[verify molten.fabric_membership.live_liveness_and_epoch_placement]

#![forbid(unsafe_code)]

#[path = "fixtures.rs"]
mod fixtures;

#[test]
fn live_membership_crash_detection_commits_raft_epoch_and_reassigns_workloads() -> fixtures::TestResult<()> {
    let mut provider = fixtures::build_provider()?;
    let req = fixtures::two_replica_request()?;

    let d1 = provider.authorize_placement(&req, 1).map_err(|e| e.to_string())?;
    let molten_fabric_membership::PlacementOutcome::Planned(plan1) = d1.outcome else {
        return Err("expected planned placement at epoch 1".to_owned());
    };
    let nodes1: std::collections::BTreeSet<String> = plan1.roles.iter().map(|r| r.node_id.clone()).collect();
    assert!(nodes1.contains("node-c"));

    // Nodes A and B remain healthy at tick 160; node C goes silent (>= 50 ticks).
    for node in ["node-a", "node-b"] {
        let probe = fixtures::signed_probe(node, 160, molten_fabric_membership::live_mesh::PeerProbeKind::Heartbeat)?;
        let (obs, prop) = provider.ingest_probe(&probe, 160).map_err(|e| e.to_string())?;
        assert_eq!(
            obs.authority_claim,
            molten_fabric_membership::live_mesh::AdvisoryAuthorityClaim::NonAuthoritativeAdvisoryOnly
        );
        assert!(!obs.committed_in_raft);
        assert!(prop.is_none());
    }
    let proposals = provider.evaluate_liveness_tick(160).map_err(|e| e.to_string())?;
    let crash_prop = proposals.first().ok_or("expected MarkUnavailable proposal")?;
    assert!(matches!(
        &crash_prop.kind,
        molten_fabric_membership::live_mesh::EpochTransitionKind::MarkUnavailable { subject_node_id, .. } if subject_node_id == "node-c"
    ));

    // Before Raft commit, authoritative epoch stays 1 and advisory observation confers zero authority.
    assert_eq!(provider.authoritative_epoch().membership_epoch, 1);
    let pre = molten_fabric_membership::observe_provider(&mut provider).map_err(|e| e.to_string())?;
    assert!(pre.failures.observations.is_empty());

    // Commit Raft epoch 2 with verified proof -> workload reassigned to {node-a, node-b}.
    let proof = molten_fabric_membership::live_mesh::RaftEpochCommitProof {
        raft_term: 2,
        raft_log_index: 12,
        raft_commit_receipt_ref: fixtures::b3_ref("raft-commit-epoch-2")?,
        fencing_token: (2u64 << 32) | 12,
        membership_epoch: crash_prop.target_membership_epoch,
        placement_epoch: crash_prop.target_placement_epoch,
        proposal_digest_ref: crash_prop.proposal_digest_ref.clone(),
    };
    let committed = provider.commit_raft_epoch(crash_prop, proof, 160).map_err(|e| e.to_string())?;
    assert_eq!((committed.membership_epoch, committed.placement_epoch), (2, 2));

    let post = molten_fabric_membership::observe_provider(&mut provider).map_err(|e| e.to_string())?;
    assert_eq!(
        post.failures.observations.get("node-c").map(|o| o.class),
        Some(molten_fabric_membership::FailureObservationClass::Unavailable)
    );
    let d2 = provider.authorize_placement(&req, 2).map_err(|e| e.to_string())?;
    let molten_fabric_membership::PlacementOutcome::Planned(plan2) = d2.outcome else {
        return Err("expected planned placement at epoch 2".to_owned());
    };
    let nodes2: std::collections::BTreeSet<String> = plan2.roles.iter().map(|r| r.node_id.clone()).collect();
    assert_eq!(nodes2, std::collections::BTreeSet::from(["node-a".to_owned(), "node-b".to_owned()]));

    let _ = fixtures::emit_receipt(&fixtures::ReceiptSpec {
        scenario: "live_membership_crash_detection_and_raft_epoch_reassignment",
        initial_state: "members={node-a,node-b,node-c},epoch=1",
        planted_fault: "node_c_silent_60_ticks",
        observed_outcome: "epoch_advanced=2,node_c=Unavailable,reassigned={node-a,node-b}",
        pass_predicate: "pre_commit_epoch_1 && post_commit_epoch_2 && reassigned_off_crashed_node",
        is_passed: committed.membership_epoch == 2 && !nodes2.contains("node-c"),
    })?;
    Ok(())
}

fn verify_probe_authentication_denials(
    provider: &mut molten_fabric_membership::live_mesh::LiveRosterSource,
) -> fixtures::TestResult<bool> {
    let mut forged =
        fixtures::signed_probe("node-a", 110, molten_fabric_membership::live_mesh::PeerProbeKind::SuspectPeer {
            target_node_id: "node-b".to_owned(),
        })?;
    forged.auth_tag = fixtures::b3_ref("forged-mac")?;
    let forged_err = provider.ingest_probe(&forged, 110);
    let is_forged_denied =
        matches!(forged_err, Err(molten_fabric_membership::live_mesh::LiveMeshError::UnauthenticatedProbe { .. }));
    assert!(is_forged_denied, "expected UnauthenticatedProbe for forged MAC, got {forged_err:?}");

    let rogue = molten_fabric_membership::live_mesh::sign_peer_probe(
        molten_fabric_membership::live_mesh::PeerProbeSignRequest {
            sender_node_id: "rogue-node".to_owned(),
            cluster_scope: "cluster-c3".to_owned(),
            membership_epoch_hint: 1,
            observed_at_ticks: 110,
            kind: molten_fabric_membership::live_mesh::PeerProbeKind::JoinIntent {
                descriptor: fixtures::descriptor(fixtures::NodeFixture {
                    node_id: "rogue-node",
                    zone: "zone-z",
                })?,
            },
            credential_ref: fixtures::b3_ref("cred-rogue")?,
            shared_secret: "rogue-secret",
        },
    )
    .map_err(|e| e.to_string())?;
    let rogue_err = provider.ingest_probe(&rogue, 110);
    let is_rogue_denied =
        matches!(rogue_err, Err(molten_fabric_membership::live_mesh::LiveMeshError::UnauthenticatedProbe { .. }));
    assert!(is_rogue_denied, "expected UnauthenticatedProbe for rogue join, got {rogue_err:?}");

    provider.auth_registry_mut().revoke_peer("node-c");
    let revoked =
        fixtures::signed_probe("node-c", 115, molten_fabric_membership::live_mesh::PeerProbeKind::DrainIntent)?;
    let revoked_err = provider.ingest_probe(&revoked, 115);
    let is_revoked_denied =
        matches!(revoked_err, Err(molten_fabric_membership::live_mesh::LiveMeshError::RevokedPeer { .. }));
    assert!(is_revoked_denied, "expected RevokedPeer, got {revoked_err:?}");
    assert_eq!(provider.rejected_probe_count(), 3);
    assert_eq!(provider.authoritative_epoch().membership_epoch, 1);
    Ok(is_forged_denied && is_rogue_denied && is_revoked_denied)
}

fn verify_advisory_and_proof_denials(
    provider: &mut molten_fabric_membership::live_mesh::LiveRosterSource,
    req: &molten_fabric_membership::PlacementRequest,
) -> fixtures::TestResult<bool> {
    let (advisory, _) = provider
        .ingest_probe(
            &fixtures::signed_probe("node-a", 120, molten_fabric_membership::live_mesh::PeerProbeKind::SuspectPeer {
                target_node_id: "node-b".to_owned(),
            })?,
            120,
        )
        .map_err(|e| e.to_string())?;
    let adv_err = provider.authorize_placement_from_advisory(&advisory);
    let is_advisory_denied = matches!(
        adv_err,
        Err(molten_fabric_membership::live_mesh::LiveMeshError::UncommittedAdvisoryObservation { .. })
    );
    assert!(is_advisory_denied, "expected UncommittedAdvisoryObservation, got {adv_err:?}");

    let future_err = provider.authorize_placement(req, 2);
    let is_future_denied =
        matches!(future_err, Err(molten_fabric_membership::live_mesh::LiveMeshError::NonMonotonicEpoch { .. }));
    assert!(is_future_denied, "expected NonMonotonicEpoch, got {future_err:?}");

    let drain_prop = provider
        .ingest_probe(
            &fixtures::signed_probe("node-b", 125, molten_fabric_membership::live_mesh::PeerProbeKind::DrainIntent)?,
            125,
        )
        .map_err(|e| e.to_string())?
        .1
        .ok_or("expected drain proposal")?;
    let bad_proof = molten_fabric_membership::live_mesh::RaftEpochCommitProof {
        raft_term: 0,
        raft_log_index: 5,
        raft_commit_receipt_ref: fixtures::b3_ref("bad-commit")?,
        fencing_token: 1,
        membership_epoch: 2,
        placement_epoch: 2,
        proposal_digest_ref: drain_prop.proposal_digest_ref.clone(),
    };
    let bad_proof_err = provider.commit_raft_epoch(&drain_prop, bad_proof, 125);
    let is_bad_proof_denied =
        matches!(bad_proof_err, Err(molten_fabric_membership::live_mesh::LiveMeshError::InvalidCommitProof { .. }));
    assert!(is_bad_proof_denied, "expected InvalidCommitProof, got {bad_proof_err:?}");
    assert_eq!(provider.authoritative_epoch().membership_epoch, 1);
    Ok(is_advisory_denied && is_future_denied && is_bad_proof_denied)
}

#[test]
fn unauthenticated_revoked_advisory_and_invalid_commit_proof_refuse_fail_closed() -> fixtures::TestResult<()> {
    let mut provider = fixtures::build_provider()?;
    let req = fixtures::two_replica_request()?;

    let is_auth_denied = verify_probe_authentication_denials(&mut provider)?;
    let is_proof_denied = verify_advisory_and_proof_denials(&mut provider, &req)?;

    let _ = fixtures::emit_receipt(&fixtures::ReceiptSpec {
        scenario: "membership_unauthenticated_revoked_advisory_and_bad_proof_denials",
        initial_state: "epoch=1,admitted={node-a,node-b,node-c}",
        planted_fault: "forged_mac + rogue_join + revoked_peer + uncommitted_advisory + future_epoch + zero_term_proof",
        observed_outcome: "rejected_probes=3,epoch_unchanged=1,all_6_negatives_denied",
        pass_predicate: "forged_denied && rogue_denied && revoked_denied && advisory_denied && future_denied && bad_proof_denied && epoch == 1",
        is_passed: is_auth_denied && is_proof_denied && provider.authoritative_epoch().membership_epoch == 1,
    })?;
    Ok(())
}
