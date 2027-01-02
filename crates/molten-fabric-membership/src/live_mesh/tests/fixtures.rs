//! Shared fixtures for [`super::super::LiveRosterSource`] unit tests.

pub(super) fn blake3_ref(label: &str) -> String {
    let val = molten_preserves_shell::record("test-ref-v1", vec![molten_preserves_shell::string(label)]);
    molten_preserves_shell::canonical_hash(&val).expect("canonical hash")
}

pub(super) struct NodeFixture<'a> {
    pub node_id: &'a str,
    pub zone: &'a str,
}

pub(super) fn node_descriptor(fixture: NodeFixture<'_>) -> crate::NodeDescriptor {
    crate::NodeDescriptor {
        schema: crate::NODE_DESCRIPTOR_SCHEMA.to_owned(),
        node_id: fixture.node_id.to_owned(),
        descriptor_ref: blake3_ref(&format!("desc-{}", fixture.node_id)),
        compatibility_ref: blake3_ref("compat-v1"),
        labels: vec![crate::NodeLabel {
            key: "zone".to_owned(),
            value: fixture.zone.to_owned(),
            authority: crate::LabelAuthority::Authoritative,
            evidence_ref: blake3_ref(&format!("zone-{}", fixture.node_id)),
        }],
        runtime_features: vec!["system-extension-v1".to_owned()],
        capacity: crate::ResourceAmount {
            cpu_millis: 4_000,
            memory_bytes: 16_000,
            storage_bytes: 32_000,
        },
    }
}

fn build_profile() -> crate::MembershipSourceProfile {
    crate::MembershipSourceProfile {
        schema: crate::MEMBERSHIP_SOURCE_PROFILE_SCHEMA.to_owned(),
        profile_id: "live-mesh-raft-v1".to_owned(),
        profile_ref: blake3_ref("live-mesh-profile"),
        provider_kind: crate::MembershipProviderKind::ConsistencyBacked,
        authority_strength: crate::MembershipAuthorityStrength::ConsistencyOrdered,
        authority_scope: "cluster-live".to_owned(),
        max_view_age_ticks: 500,
        non_claims: crate::REQUIRED_MEMBERSHIP_NON_CLAIMS.to_vec(),
    }
}

fn build_initial_epoch(profile_ref: &str) -> super::super::AuthoritativeRosterEpoch {
    let descriptors = vec![
        node_descriptor(NodeFixture {
            node_id: "node-a",
            zone: "zone-a",
        }),
        node_descriptor(NodeFixture {
            node_id: "node-b",
            zone: "zone-b",
        }),
        node_descriptor(NodeFixture {
            node_id: "node-c",
            zone: "zone-c",
        }),
    ];
    let members: Vec<crate::MembershipMember> = descriptors
        .iter()
        .map(|d| crate::MembershipMember {
            node_id: d.node_id.clone(),
            descriptor_ref: d.descriptor_ref.clone(),
            eligibility_ref: blake3_ref(&format!("elig-{}", d.node_id)),
        })
        .collect();
    let member_ids: Vec<String> = members.iter().map(|m| m.node_id.clone()).collect();
    let receipt_ref = blake3_ref("raft-genesis-commit");
    let commit_proof = super::super::RaftEpochCommitProof {
        raft_term: 1,
        raft_log_index: 1,
        raft_commit_receipt_ref: receipt_ref.clone(),
        fencing_token: 1,
        membership_epoch: 1,
        placement_epoch: 1,
        proposal_digest_ref: blake3_ref("genesis-proposal"),
    };
    let epoch_digest_ref = super::super::canonical_epoch_digest(&super::super::EpochDigestInput {
        membership_epoch: 1,
        placement_epoch: 1,
        raft_term: 1,
        raft_log_index: 1,
        raft_commit_receipt_ref: &receipt_ref,
        member_ids: &member_ids,
    })
    .expect("epoch digest");
    assert_eq!(members.len(), 3);
    assert!(!epoch_digest_ref.is_empty());
    super::super::AuthoritativeRosterEpoch {
        membership_epoch: 1,
        placement_epoch: 1,
        commit_proof,
        view: crate::MembershipView {
            schema: crate::MEMBERSHIP_VIEW_SCHEMA.to_owned(),
            view_id: "live-mesh-view".to_owned(),
            epoch: 1,
            source_profile_ref: profile_ref.to_owned(),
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
        drained_nodes: std::collections::BTreeSet::new(),
        observed_now_ticks: 100,
        epoch_digest_ref,
    }
}

pub(super) fn build_three_node_provider() -> super::super::LiveRosterSource {
    let profile = build_profile();
    let initial_epoch = build_initial_epoch(&profile.profile_ref);
    let mut registry = super::super::PeerProbeAuthRegistry::new("cluster-live");
    for node in ["node-a", "node-b", "node-c"] {
        registry
            .register_peer(node, blake3_ref(&format!("cred-{node}")), format!("secret-material-for-{node}"))
            .expect("register peer");
    }
    let liveness = super::super::LivenessWindowConfig {
        suspect_after_ticks: 20,
        unavailable_after_ticks: 50,
        observation_ttl_ticks: 200,
        detector_profile: crate::FailureDetectorProfile {
            profile_id: "iroh-liveness-v1".to_owned(),
            profile_ref: blake3_ref("iroh-detector"),
            time_basis_ref: blake3_ref("logical-fabric-ticks"),
            max_observation_age_ticks: 200,
            non_claims: crate::REQUIRED_FAILURE_NON_CLAIMS.to_vec(),
        },
    };
    assert_eq!(initial_epoch.view.members.len(), 3);
    assert!(liveness.unavailable_after_ticks > liveness.suspect_after_ticks);
    super::super::LiveRosterSource::new(profile, blake3_ref("compat-v1"), registry, liveness, initial_epoch)
        .expect("build provider")
}

pub(super) fn two_replica_request() -> crate::PlacementRequest {
    crate::PlacementRequest {
        requirements: crate::RoleRequirements {
            extension_id: "ext-actor".to_owned(),
            service_id: "svc-mesh".to_owned(),
            role_kind: "replica".to_owned(),
            replica_count: 2,
            per_replica: crate::ResourceAmount {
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

pub(super) fn signed_probe(node: &str, ticks: u64, kind: super::super::PeerProbeKind) -> super::super::SignedPeerProbe {
    let secret = format!("secret-material-for-{node}");
    super::super::sign_peer_probe(super::super::PeerProbeSignRequest {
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
