//! Positive and planted negative verification tests for [`super::MeshMembershipProvider`].

use std::collections::BTreeSet;

use super::AdvisoryAuthorityClaim;
use super::AuthoritativeMembershipEpoch;
use super::EpochTransitionKind;
use super::LiveMeshError;
use super::LivenessWindowConfig;
use super::MeshMembershipProvider;
use super::PeerProbeAuthRegistry;
use super::PeerProbeKind;
use super::RaftEpochCommitProof;
use super::canonical_epoch_digest;
use super::sign_peer_probe;
use crate::FailureDetectorProfile;
use crate::FailureObservationClass;
use crate::LabelAuthority;
use crate::MEMBERSHIP_SOURCE_PROFILE_SCHEMA;
use crate::MEMBERSHIP_VIEW_SCHEMA;
use crate::MembershipAuthorityStrength;
use crate::MembershipMember;
use crate::MembershipProviderKind;
use crate::MembershipSourceProfile;
use crate::MembershipView;
use crate::NODE_DESCRIPTOR_SCHEMA;
use crate::NodeDescriptor;
use crate::NodeLabel;
use crate::PlacementOutcome;
use crate::PlacementRequest;
use crate::REQUIRED_FAILURE_NON_CLAIMS;
use crate::REQUIRED_MEMBERSHIP_NON_CLAIMS;
use crate::ResourceAmount;
use crate::RoleRequirements;
use crate::observe_provider;

fn blake3_ref(label: &str) -> String {
    let val = molten_preserves_shell::record("test-ref-v1", vec![molten_preserves_shell::string(label)]);
    molten_preserves_shell::canonical_hash(&val).expect("canonical hash")
}

fn node_descriptor(node_id: &str, zone: &str) -> NodeDescriptor {
    NodeDescriptor {
        schema: NODE_DESCRIPTOR_SCHEMA.to_owned(),
        node_id: node_id.to_owned(),
        descriptor_ref: blake3_ref(&format!("desc-{node_id}")),
        compatibility_ref: blake3_ref("compat-v1"),
        labels: vec![NodeLabel {
            key: "zone".to_owned(),
            value: zone.to_owned(),
            authority: LabelAuthority::Authoritative,
            evidence_ref: blake3_ref(&format!("zone-{node_id}")),
        }],
        runtime_features: vec!["system-extension-v1".to_owned()],
        capacity: ResourceAmount {
            cpu_millis: 4_000,
            memory_bytes: 16_000,
            storage_bytes: 32_000,
        },
    }
}

fn build_three_node_provider() -> MeshMembershipProvider {
    let profile = MembershipSourceProfile {
        schema: MEMBERSHIP_SOURCE_PROFILE_SCHEMA.to_owned(),
        profile_id: "live-mesh-raft-v1".to_owned(),
        profile_ref: blake3_ref("live-mesh-profile"),
        provider_kind: MembershipProviderKind::ConsistencyBacked,
        authority_strength: MembershipAuthorityStrength::ConsistencyOrdered,
        authority_scope: "cluster-live".to_owned(),
        max_view_age_ticks: 500,
        non_claims: REQUIRED_MEMBERSHIP_NON_CLAIMS.to_vec(),
    };
    let descriptors = vec![
        node_descriptor("node-a", "zone-a"),
        node_descriptor("node-b", "zone-b"),
        node_descriptor("node-c", "zone-c"),
    ];
    let members: Vec<MembershipMember> = descriptors
        .iter()
        .map(|d| MembershipMember {
            node_id: d.node_id.clone(),
            descriptor_ref: d.descriptor_ref.clone(),
            eligibility_ref: blake3_ref(&format!("elig-{}", d.node_id)),
        })
        .collect();
    let member_ids: Vec<String> = members.iter().map(|m| m.node_id.clone()).collect();
    let receipt_ref = blake3_ref("raft-genesis-commit");
    let commit_proof = RaftEpochCommitProof {
        raft_term: 1,
        raft_log_index: 1,
        raft_commit_receipt_ref: receipt_ref.clone(),
        fencing_token: 1,
        membership_epoch: 1,
        placement_epoch: 1,
        proposal_digest_ref: blake3_ref("genesis-proposal"),
    };
    let epoch_digest_ref = canonical_epoch_digest(&super::EpochDigestInput {
        membership_epoch: 1,
        placement_epoch: 1,
        raft_term: 1,
        raft_log_index: 1,
        raft_commit_receipt_ref: &receipt_ref,
        member_ids: &member_ids,
    })
    .expect("epoch digest");
    let initial_epoch = AuthoritativeMembershipEpoch {
        membership_epoch: 1,
        placement_epoch: 1,
        commit_proof,
        view: MembershipView {
            schema: MEMBERSHIP_VIEW_SCHEMA.to_owned(),
            view_id: "live-mesh-view".to_owned(),
            epoch: 1,
            source_profile_ref: profile.profile_ref.clone(),
            source_evidence_ref: receipt_ref,
            authority_ref: blake3_ref("raft-authority"),
            eligibility_policy_ref: blake3_ref("elig-policy"),
            observed_at_ticks: 100,
            valid_until_ticks: 600,
            members,
        },
        descriptors,
        committed_failure_observations: Vec::new(),
        reservations: Vec::new(),
        drained_nodes: BTreeSet::new(),
        observed_now_ticks: 100,
        epoch_digest_ref,
    };

    let mut registry = PeerProbeAuthRegistry::new("cluster-live");
    for node in ["node-a", "node-b", "node-c"] {
        registry
            .register_peer(node, blake3_ref(&format!("cred-{node}")), format!("secret-material-for-{node}"))
            .expect("register peer");
    }

    let liveness = LivenessWindowConfig {
        suspect_after_ticks: 20,
        unavailable_after_ticks: 50,
        observation_ttl_ticks: 200,
        detector_profile: FailureDetectorProfile {
            profile_id: "iroh-liveness-v1".to_owned(),
            profile_ref: blake3_ref("iroh-detector"),
            time_basis_ref: blake3_ref("logical-fabric-ticks"),
            max_observation_age_ticks: 200,
            non_claims: REQUIRED_FAILURE_NON_CLAIMS.to_vec(),
        },
    };
    MeshMembershipProvider::new(profile, blake3_ref("compat-v1"), registry, liveness, initial_epoch)
        .expect("build provider")
}

fn two_replica_request() -> PlacementRequest {
    PlacementRequest {
        requirements: RoleRequirements {
            extension_id: "ext-actor".to_owned(),
            service_id: "svc-mesh".to_owned(),
            role_kind: "replica".to_owned(),
            replica_count: 2,
            per_replica: ResourceAmount {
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
            policy_ref: blake3_ref("placement-policy"),
        },
        current_assignments: Vec::new(),
        current_reservations: Vec::new(),
        failure_observations: Vec::new(),
        detector_profiles: Vec::new(),
        tie_break_order: vec!["node-c".to_owned(), "node-a".to_owned(), "node-b".to_owned()],
        conflicting_view_refs: Vec::new(),
        now_ticks: 100,
    }
}

fn signed_probe(node: &str, ticks: u64, kind: PeerProbeKind) -> super::SignedPeerProbe {
    let secret = format!("secret-material-for-{node}");
    sign_peer_probe(super::PeerProbeSignRequest {
        sender_node_id: node.to_owned(),
        cluster_scope: "cluster-live".to_owned(),
        membership_epoch_hint: 1,
        observed_at_ticks: ticks,
        kind,
        credential_ref: blake3_ref(&format!("cred-{node}")),
        shared_secret: &secret,
    })
    .expect("sign probe")
}

// r[verify molten.fabric_membership.live_liveness_and_epoch_placement]
#[test]
fn crash_detection_commits_raft_epoch_and_reassigns_workloads_without_manual_replace_snapshot() {
    let mut provider = build_three_node_provider();

    let initial_decision = provider.authorize_placement(&two_replica_request(), 1).expect("epoch 1 placement");
    let PlacementOutcome::Planned(initial_plan) = initial_decision.outcome else {
        panic!("expected planned placement at epoch 1");
    };
    let initial_nodes: BTreeSet<String> = initial_plan.roles.iter().map(|r| r.node_id.clone()).collect();
    assert!(initial_nodes.contains("node-c"));

    // Nodes A and B keep sending authenticated heartbeats at tick 160; node C stops responding!
    for node in ["node-a", "node-b"] {
        let probe = signed_probe(node, 160, PeerProbeKind::Heartbeat);
        let (obs, proposal) = provider.ingest_probe(&probe, 160).expect("ingest heartbeat");
        assert_eq!(obs.authority_claim, AdvisoryAuthorityClaim::NonAuthoritativeAdvisoryOnly);
        assert!(!obs.committed_in_raft);
        assert!(proposal.is_none());
    }

    // Node-c silent for 60 >= 50 ticks -> advisory Unavailable + deterministic Raft proposal.
    let proposals = provider.evaluate_liveness_tick(160).expect("evaluate liveness");
    assert_eq!(proposals.len(), 1);
    let crash_proposal = &proposals[0];
    assert!(matches!(
        &crash_proposal.kind,
        EpochTransitionKind::MarkUnavailable { subject_node_id, .. } if subject_node_id == "node-c"
    ));

    // BEFORE Raft commits, advisory observation confers ZERO placement authority.
    assert_eq!(provider.authoritative_epoch().membership_epoch, 1);
    let pre_commit_obs = observe_provider(&mut provider).expect("observe pre-commit");
    assert_eq!(pre_commit_obs.membership.admitted.view.epoch, 1);
    assert!(pre_commit_obs.failures.observations.is_empty());

    // Raft commits epoch 2 with a verified RaftEpochCommitProof.
    let proof = RaftEpochCommitProof {
        raft_term: 2,
        raft_log_index: 9,
        raft_commit_receipt_ref: blake3_ref("raft-commit-epoch-2"),
        fencing_token: (2_u64 << 32) | 9,
        membership_epoch: crash_proposal.target_membership_epoch,
        placement_epoch: crash_proposal.target_placement_epoch,
        proposal_digest_ref: crash_proposal.proposal_digest_ref.clone(),
    };
    let committed = provider.commit_raft_epoch(crash_proposal, proof, 160).expect("commit raft epoch 2");
    assert_eq!((committed.membership_epoch, committed.placement_epoch), (2, 2));

    let post_commit_obs = observe_provider(&mut provider).expect("observe post-commit");
    assert_eq!(post_commit_obs.membership.admitted.view.epoch, 2);
    assert_eq!(
        post_commit_obs.failures.observations.get("node-c").map(|o| o.class),
        Some(FailureObservationClass::Unavailable)
    );

    let reassigned = provider.authorize_placement(&two_replica_request(), 2).expect("epoch 2 placement");
    let PlacementOutcome::Planned(reassigned_plan) = reassigned.outcome else {
        panic!("expected planned placement at epoch 2");
    };
    let selected: BTreeSet<String> = reassigned_plan.roles.iter().map(|r| r.node_id.clone()).collect();
    assert_eq!(selected, BTreeSet::from(["node-a".to_owned(), "node-b".to_owned()]));
}

// r[verify molten.fabric_membership.live_liveness_and_epoch_placement]
#[test]
fn unauthenticated_revoked_and_uncommitted_advisory_observations_are_refused_fail_closed() {
    let mut provider = build_three_node_provider();

    // 1. Forged probe with bad auth_tag MUST deny fail-closed without mutating epochs/observations.
    let mut forged = signed_probe("node-a", 110, PeerProbeKind::SuspectPeer {
        target_node_id: "node-b".to_owned(),
    });
    forged.auth_tag = blake3_ref("forged-mac");
    assert!(matches!(provider.ingest_probe(&forged, 110), Err(LiveMeshError::UnauthenticatedProbe { .. })));

    // 2. Unregistered peer emitting forged join intent MUST deny fail-closed.
    let rogue_join = sign_peer_probe(super::PeerProbeSignRequest {
        sender_node_id: "rogue-node".to_owned(),
        cluster_scope: "cluster-live".to_owned(),
        membership_epoch_hint: 1,
        observed_at_ticks: 110,
        kind: PeerProbeKind::JoinIntent {
            descriptor: node_descriptor("rogue-node", "zone-z"),
        },
        credential_ref: blake3_ref("cred-rogue"),
        shared_secret: "rogue-secret-material-0000",
    })
    .expect("sign rogue");
    assert!(matches!(provider.ingest_probe(&rogue_join, 110), Err(LiveMeshError::UnauthenticatedProbe { .. })));

    // 3. Revoked peer probe MUST deny fail-closed.
    provider.auth_registry_mut().revoke_peer("node-c");
    let revoked_probe = signed_probe("node-c", 115, PeerProbeKind::DrainIntent);
    assert!(matches!(provider.ingest_probe(&revoked_probe, 115), Err(LiveMeshError::RevokedPeer { .. })));
    assert_eq!(provider.rejected_probe_count(), 3);
    assert_eq!(provider.authoritative_epoch().membership_epoch, 1);
    assert!(provider.advisory_observations().is_empty());

    // 4. Valid authenticated suspect probe produces strictly advisory observation; refuses authority.
    let valid_suspect = signed_probe("node-a", 120, PeerProbeKind::SuspectPeer {
        target_node_id: "node-b".to_owned(),
    });
    let (advisory, _) = provider.ingest_probe(&valid_suspect, 120).expect("ingest valid suspect");
    assert_eq!(advisory.authority_claim, AdvisoryAuthorityClaim::NonAuthoritativeAdvisoryOnly);
    assert!(!advisory.committed_in_raft);
    assert!(matches!(
        provider.authorize_placement_from_advisory(&advisory),
        Err(LiveMeshError::UncommittedAdvisoryObservation { .. })
    ));

    // Uncommitted future epoch & invalid zero-term Raft commit proof MUST deny fail-closed.
    assert!(matches!(
        provider.authorize_placement(&two_replica_request(), 2),
        Err(LiveMeshError::NonMonotonicEpoch {
            current_membership_epoch: 1,
            presented_membership_epoch: 2,
        })
    ));
    let drain_prop = provider
        .ingest_probe(&signed_probe("node-b", 125, PeerProbeKind::DrainIntent), 125)
        .expect("ingest drain")
        .1
        .expect("drain proposal");
    let bad_proof = RaftEpochCommitProof {
        raft_term: 0,
        raft_log_index: 5,
        raft_commit_receipt_ref: blake3_ref("bad-commit"),
        fencing_token: 1,
        membership_epoch: 2,
        placement_epoch: 2,
        proposal_digest_ref: drain_prop.proposal_digest_ref.clone(),
    };
    assert!(matches!(
        provider.commit_raft_epoch(&drain_prop, bad_proof, 125),
        Err(LiveMeshError::InvalidCommitProof { .. })
    ));
    assert_eq!(provider.authoritative_epoch().membership_epoch, 1);
}
