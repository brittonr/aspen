//! C3 (`unify-live-fabric-control-and-data-plane`) Phase 5 positive and planted-negative
//! integration tests for live `MeshMembershipProvider` crash detection, Raft-committed epoch
//! placement reassignment, and fail-closed refusal of unauthenticated probes, revoked peers,
//! uncommitted advisory observations, and invalid commit proofs.

// r[verify molten.fabric_membership.live_liveness_and_epoch_placement]

#![forbid(unsafe_code)]

type TestResult<T> = core::result::Result<T, String>;

fn b3_ref(label: &str) -> TestResult<String> {
    let val = molten_preserves_shell::record("c3-membership-ref-v1", vec![molten_preserves_shell::string(label)]);
    molten_preserves_shell::canonical_hash(&val).map_err(|e| e.to_string())
}

struct ReceiptSpec<'a> {
    scenario: &'a str,
    initial_state: &'a str,
    planted_fault: &'a str,
    observed_outcome: &'a str,
    pass_predicate: &'a str,
    is_passed: bool,
}

fn emit_receipt(spec: &ReceiptSpec<'_>) -> TestResult<String> {
    if !spec.is_passed {
        return Err(format!("membership receipt failed predicate for {}", spec.scenario));
    }
    let val = molten_preserves_shell::record("molten-c3-membership-receipt-v1", vec![
        molten_preserves_shell::string(spec.scenario),
        molten_preserves_shell::string(spec.initial_state),
        molten_preserves_shell::string(spec.planted_fault),
        molten_preserves_shell::string(spec.observed_outcome),
        molten_preserves_shell::string(spec.pass_predicate),
    ]);
    let receipt_ref = molten_preserves_shell::canonical_hash(&val).map_err(|e| e.to_string())?;
    if !receipt_ref.starts_with("blake3:") || receipt_ref.len() != 71 {
        return Err(format!("invalid canonical receipt ref: {receipt_ref}"));
    }
    println!(
        "c3_membership_receipt scenario={} ref={receipt_ref} outcome={}",
        spec.scenario, spec.observed_outcome
    );
    Ok(receipt_ref)
}

fn descriptor(node_id: &str, zone: &str) -> TestResult<molten_fabric_membership::NodeDescriptor> {
    Ok(molten_fabric_membership::NodeDescriptor {
        schema: molten_fabric_membership::NODE_DESCRIPTOR_SCHEMA.to_owned(),
        node_id: node_id.to_owned(),
        descriptor_ref: b3_ref(&format!("desc-{node_id}"))?,
        compatibility_ref: b3_ref("compat-v1")?,
        labels: vec![molten_fabric_membership::NodeLabel {
            key: "zone".to_owned(),
            value: zone.to_owned(),
            authority: molten_fabric_membership::LabelAuthority::Authoritative,
            evidence_ref: b3_ref(&format!("zone-{node_id}"))?,
        }],
        runtime_features: vec!["system-extension-v1".to_owned()],
        capacity: molten_fabric_membership::ResourceAmount {
            cpu_millis: 4_000,
            memory_bytes: 16_000,
            storage_bytes: 32_000,
        },
    })
}

fn build_provider() -> TestResult<molten_fabric_membership::live_mesh::MeshMembershipProvider> {
    let profile = molten_fabric_membership::MembershipSourceProfile {
        schema: molten_fabric_membership::MEMBERSHIP_SOURCE_PROFILE_SCHEMA.to_owned(),
        profile_id: "live-mesh-raft-v1".to_owned(),
        profile_ref: b3_ref("live-mesh-profile")?,
        provider_kind: molten_fabric_membership::MembershipProviderKind::ConsistencyBacked,
        authority_strength: molten_fabric_membership::MembershipAuthorityStrength::ConsistencyOrdered,
        authority_scope: "cluster-c3".to_owned(),
        max_view_age_ticks: 500,
        non_claims: molten_fabric_membership::REQUIRED_MEMBERSHIP_NON_CLAIMS.to_vec(),
    };
    let descriptors = vec![
        descriptor("node-a", "zone-a")?,
        descriptor("node-b", "zone-b")?,
        descriptor("node-c", "zone-c")?,
    ];
    let mut members = Vec::with_capacity(descriptors.len());
    for d in &descriptors {
        members.push(molten_fabric_membership::MembershipMember {
            node_id: d.node_id.clone(),
            descriptor_ref: d.descriptor_ref.clone(),
            eligibility_ref: b3_ref(&format!("elig-{}", d.node_id))?,
        });
    }
    let member_ids: Vec<String> = members.iter().map(|m| m.node_id.clone()).collect();
    let receipt_ref = b3_ref("raft-genesis-commit")?;
    let commit_proof = molten_fabric_membership::live_mesh::RaftEpochCommitProof {
        raft_term: 1,
        raft_log_index: 1,
        raft_commit_receipt_ref: receipt_ref.clone(),
        fencing_token: 1,
        membership_epoch: 1,
        placement_epoch: 1,
        proposal_digest_ref: b3_ref("genesis-proposal")?,
    };
    let epoch_digest_ref = molten_fabric_membership::live_mesh::canonical_epoch_digest(
        &molten_fabric_membership::live_mesh::EpochDigestInput {
            membership_epoch: 1,
            placement_epoch: 1,
            raft_term: 1,
            raft_log_index: 1,
            raft_commit_receipt_ref: &receipt_ref,
            member_ids: &member_ids,
        },
    )
    .map_err(|e| e.to_string())?;
    let initial_epoch = molten_fabric_membership::live_mesh::AuthoritativeMembershipEpoch {
        membership_epoch: 1,
        placement_epoch: 1,
        commit_proof,
        view: molten_fabric_membership::MembershipView {
            schema: molten_fabric_membership::MEMBERSHIP_VIEW_SCHEMA.to_owned(),
            view_id: "live-mesh-view".to_owned(),
            epoch: 1,
            source_profile_ref: profile.profile_ref.clone(),
            source_evidence_ref: receipt_ref,
            authority_ref: b3_ref("raft-authority")?,
            eligibility_policy_ref: b3_ref("elig-policy")?,
            observed_at_ticks: 100,
            valid_until_ticks: 600,
            members,
        },
        descriptors,
        committed_failure_observations: Vec::new(),
        reservations: Vec::new(),
        drained_nodes: std::collections::BTreeSet::new(),
        observed_now_ticks: 100,
        epoch_digest_ref,
    };
    let mut registry = molten_fabric_membership::live_mesh::PeerProbeAuthRegistry::new("cluster-c3");
    for node in ["node-a", "node-b", "node-c"] {
        registry
            .register_peer(node, b3_ref(&format!("cred-{node}"))?, format!("secret-for-{node}"))
            .map_err(|e| e.to_string())?;
    }
    let liveness = molten_fabric_membership::live_mesh::LivenessWindowConfig {
        suspect_after_ticks: 20,
        unavailable_after_ticks: 50,
        observation_ttl_ticks: 200,
        detector_profile: molten_fabric_membership::FailureDetectorProfile {
            profile_id: "iroh-liveness-v1".to_owned(),
            profile_ref: b3_ref("iroh-detector")?,
            time_basis_ref: b3_ref("logical-ticks")?,
            max_observation_age_ticks: 200,
            non_claims: molten_fabric_membership::REQUIRED_FAILURE_NON_CLAIMS.to_vec(),
        },
    };
    molten_fabric_membership::live_mesh::MeshMembershipProvider::new(
        profile,
        b3_ref("compat-v1")?,
        registry,
        liveness,
        initial_epoch,
    )
    .map_err(|e| e.to_string())
}

fn two_replica_request() -> TestResult<molten_fabric_membership::PlacementRequest> {
    Ok(molten_fabric_membership::PlacementRequest {
        requirements: molten_fabric_membership::RoleRequirements {
            extension_id: "ext-actor".to_owned(),
            service_id: "svc-c3".to_owned(),
            role_kind: "replica".to_owned(),
            replica_count: 2,
            per_replica: molten_fabric_membership::ResourceAmount {
                cpu_millis: 500,
                memory_bytes: 1_000,
                storage_bytes: 2_000,
            },
            required_features: vec!["system-extension-v1".to_owned()],
            required_labels: Vec::new(),
            preferred_labels: Vec::new(),
            anti_affinity_label_keys: vec!["zone".to_owned()],
            distinct_nodes: true,
            avoid_suspected: true,
            allow_degraded: false,
            policy_ref: b3_ref("placement-policy")?,
        },
        current_assignments: Vec::new(),
        current_reservations: Vec::new(),
        failure_observations: Vec::new(),
        detector_profiles: Vec::new(),
        tie_break_order: vec!["node-c".to_owned(), "node-a".to_owned(), "node-b".to_owned()],
        conflicting_view_refs: Vec::new(),
        now_ticks: 100,
    })
}

fn signed_probe(
    node: &str,
    ticks: u64,
    kind: molten_fabric_membership::live_mesh::PeerProbeKind,
) -> TestResult<molten_fabric_membership::live_mesh::SignedPeerProbe> {
    let secret = format!("secret-for-{node}");
    molten_fabric_membership::live_mesh::sign_peer_probe(molten_fabric_membership::live_mesh::PeerProbeSignRequest {
        sender_node_id: node.to_owned(),
        cluster_scope: "cluster-c3".to_owned(),
        membership_epoch_hint: 1,
        observed_at_ticks: ticks,
        kind,
        credential_ref: b3_ref(&format!("cred-{node}"))?,
        shared_secret: &secret,
    })
    .map_err(|e| e.to_string())
}

#[test]
fn live_membership_crash_detection_commits_raft_epoch_and_reassigns_workloads() -> TestResult<()> {
    let mut provider = build_provider()?;
    let req = two_replica_request()?;

    let d1 = provider.authorize_placement(&req, 1).map_err(|e| e.to_string())?;
    let molten_fabric_membership::PlacementOutcome::Planned(plan1) = d1.outcome else {
        return Err("expected planned placement at epoch 1".to_owned());
    };
    let nodes1: std::collections::BTreeSet<String> = plan1.roles.iter().map(|r| r.node_id.clone()).collect();
    assert!(nodes1.contains("node-c"));

    // Nodes A and B remain healthy at tick 160; node C goes silent (>= 50 ticks).
    for node in ["node-a", "node-b"] {
        let probe = signed_probe(node, 160, molten_fabric_membership::live_mesh::PeerProbeKind::Heartbeat)?;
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
        raft_commit_receipt_ref: b3_ref("raft-commit-epoch-2")?,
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

    let _ = emit_receipt(&ReceiptSpec {
        scenario: "live_membership_crash_detection_and_raft_epoch_reassignment",
        initial_state: "members={node-a,node-b,node-c},epoch=1",
        planted_fault: "node_c_silent_60_ticks",
        observed_outcome: "epoch_advanced=2,node_c=Unavailable,reassigned={node-a,node-b}",
        pass_predicate: "pre_commit_epoch_1 && post_commit_epoch_2 && reassigned_off_crashed_node",
        is_passed: committed.membership_epoch == 2 && !nodes2.contains("node-c"),
    })?;
    Ok(())
}

#[test]
fn unauthenticated_revoked_advisory_and_invalid_commit_proof_refuse_fail_closed() -> TestResult<()> {
    let mut provider = build_provider()?;
    let req = two_replica_request()?;

    // 1. Forged MAC probe denied with zero epoch mutation.
    let mut forged = signed_probe("node-a", 110, molten_fabric_membership::live_mesh::PeerProbeKind::SuspectPeer {
        target_node_id: "node-b".to_owned(),
    })?;
    forged.auth_tag = b3_ref("forged-mac")?;
    let forged_err = provider.ingest_probe(&forged, 110);
    let is_forged_denied =
        matches!(forged_err, Err(molten_fabric_membership::live_mesh::LiveMeshError::UnauthenticatedProbe { .. }));
    assert!(is_forged_denied, "expected UnauthenticatedProbe for forged MAC, got {forged_err:?}");

    // 2. Unregistered rogue peer join intent denied.
    let rogue = molten_fabric_membership::live_mesh::sign_peer_probe(
        molten_fabric_membership::live_mesh::PeerProbeSignRequest {
            sender_node_id: "rogue-node".to_owned(),
            cluster_scope: "cluster-c3".to_owned(),
            membership_epoch_hint: 1,
            observed_at_ticks: 110,
            kind: molten_fabric_membership::live_mesh::PeerProbeKind::JoinIntent {
                descriptor: descriptor("rogue-node", "zone-z")?,
            },
            credential_ref: b3_ref("cred-rogue")?,
            shared_secret: "rogue-secret",
        },
    )
    .map_err(|e| e.to_string())?;
    let rogue_err = provider.ingest_probe(&rogue, 110);
    let is_rogue_denied =
        matches!(rogue_err, Err(molten_fabric_membership::live_mesh::LiveMeshError::UnauthenticatedProbe { .. }));
    assert!(is_rogue_denied, "expected UnauthenticatedProbe for rogue join, got {rogue_err:?}");

    // 3. Revoked peer probe denied.
    provider.auth_registry_mut().revoke_peer("node-c");
    let revoked = signed_probe("node-c", 115, molten_fabric_membership::live_mesh::PeerProbeKind::DrainIntent)?;
    let revoked_err = provider.ingest_probe(&revoked, 115);
    let is_revoked_denied =
        matches!(revoked_err, Err(molten_fabric_membership::live_mesh::LiveMeshError::RevokedPeer { .. }));
    assert!(is_revoked_denied, "expected RevokedPeer, got {revoked_err:?}");
    assert_eq!(provider.rejected_probe_count(), 3);
    assert_eq!(provider.authoritative_epoch().membership_epoch, 1);

    // 4. Authenticated advisory observation refuses placement authority.
    let (advisory, _) = provider
        .ingest_probe(
            &signed_probe("node-a", 120, molten_fabric_membership::live_mesh::PeerProbeKind::SuspectPeer {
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

    // 5. Uncommitted future epoch & invalid zero-term Raft commit proof deny fail-closed.
    let future_err = provider.authorize_placement(&req, 2);
    let is_future_denied =
        matches!(future_err, Err(molten_fabric_membership::live_mesh::LiveMeshError::NonMonotonicEpoch { .. }));
    assert!(is_future_denied, "expected NonMonotonicEpoch, got {future_err:?}");
    let drain_prop = provider
        .ingest_probe(
            &signed_probe("node-b", 125, molten_fabric_membership::live_mesh::PeerProbeKind::DrainIntent)?,
            125,
        )
        .map_err(|e| e.to_string())?
        .1
        .ok_or("expected drain proposal")?;
    let bad_proof = molten_fabric_membership::live_mesh::RaftEpochCommitProof {
        raft_term: 0,
        raft_log_index: 5,
        raft_commit_receipt_ref: b3_ref("bad-commit")?,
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

    let _ = emit_receipt(&ReceiptSpec {
        scenario: "membership_unauthenticated_revoked_advisory_and_bad_proof_denials",
        initial_state: "epoch=1,admitted={node-a,node-b,node-c}",
        planted_fault: "forged_mac + rogue_join + revoked_peer + uncommitted_advisory + future_epoch + zero_term_proof",
        observed_outcome: "rejected_probes=3,epoch_unchanged=1,all_6_negatives_denied",
        pass_predicate: "forged_denied && rogue_denied && revoked_denied && advisory_denied && future_denied && bad_proof_denied && epoch == 1",
        is_passed: is_forged_denied
            && is_rogue_denied
            && is_revoked_denied
            && is_advisory_denied
            && is_future_denied
            && is_bad_proof_denied
            && provider.authoritative_epoch().membership_epoch == 1,
    })?;
    Ok(())
}
