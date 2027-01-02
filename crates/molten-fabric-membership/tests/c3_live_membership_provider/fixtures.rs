//! Shared fixtures for `c3_live_membership_provider` integration tests.

pub(super) type TestResult<T> = core::result::Result<T, String>;

pub(super) fn b3_ref(label: &str) -> TestResult<String> {
    let val = molten_preserves_shell::record("c3-membership-ref-v1", vec![molten_preserves_shell::string(label)]);
    molten_preserves_shell::canonical_hash(&val).map_err(|e| e.to_string())
}

pub(super) struct ReceiptSpec<'a> {
    pub(super) scenario: &'a str,
    pub(super) initial_state: &'a str,
    pub(super) planted_fault: &'a str,
    pub(super) observed_outcome: &'a str,
    pub(super) pass_predicate: &'a str,
    pub(super) is_passed: bool,
}

pub(super) fn emit_receipt(spec: &ReceiptSpec<'_>) -> TestResult<String> {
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
    assert!(spec.is_passed);
    assert!(receipt_ref.starts_with("blake3:"));
    Ok(receipt_ref)
}

pub(super) struct NodeFixture<'a> {
    pub node_id: &'a str,
    pub zone: &'a str,
}

pub(super) fn descriptor(fixture: NodeFixture<'_>) -> TestResult<molten_fabric_membership::NodeDescriptor> {
    Ok(molten_fabric_membership::NodeDescriptor {
        schema: molten_fabric_membership::NODE_DESCRIPTOR_SCHEMA.to_owned(),
        node_id: fixture.node_id.to_owned(),
        descriptor_ref: b3_ref(&format!("desc-{}", fixture.node_id))?,
        compatibility_ref: b3_ref("compat-v1")?,
        labels: vec![molten_fabric_membership::NodeLabel {
            key: "zone".to_owned(),
            value: fixture.zone.to_owned(),
            authority: molten_fabric_membership::LabelAuthority::Authoritative,
            evidence_ref: b3_ref(&format!("zone-{}", fixture.node_id))?,
        }],
        runtime_features: vec!["system-extension-v1".to_owned()],
        capacity: molten_fabric_membership::ResourceAmount {
            cpu_millis: 4_000,
            memory_bytes: 16_000,
            storage_bytes: 32_000,
        },
    })
}

fn build_profile() -> TestResult<molten_fabric_membership::MembershipSourceProfile> {
    Ok(molten_fabric_membership::MembershipSourceProfile {
        schema: molten_fabric_membership::MEMBERSHIP_SOURCE_PROFILE_SCHEMA.to_owned(),
        profile_id: "live-mesh-raft-v1".to_owned(),
        profile_ref: b3_ref("live-mesh-profile")?,
        provider_kind: molten_fabric_membership::MembershipProviderKind::ConsistencyBacked,
        authority_strength: molten_fabric_membership::MembershipAuthorityStrength::ConsistencyOrdered,
        authority_scope: "cluster-c3".to_owned(),
        max_view_age_ticks: 500,
        non_claims: molten_fabric_membership::REQUIRED_MEMBERSHIP_NON_CLAIMS.to_vec(),
    })
}

fn build_genesis_commit_proof(
    receipt_ref: &str,
) -> TestResult<molten_fabric_membership::live_mesh::RaftEpochCommitProof> {
    Ok(molten_fabric_membership::live_mesh::RaftEpochCommitProof {
        raft_term: 1,
        raft_log_index: 1,
        raft_commit_receipt_ref: receipt_ref.to_owned(),
        fencing_token: 1,
        membership_epoch: 1,
        placement_epoch: 1,
        proposal_digest_ref: b3_ref("genesis-proposal")?,
    })
}

fn build_initial_epoch(profile_ref: &str) -> TestResult<molten_fabric_membership::live_mesh::AuthoritativeRosterEpoch> {
    let descriptors = vec![
        descriptor(NodeFixture {
            node_id: "node-a",
            zone: "zone-a",
        })?,
        descriptor(NodeFixture {
            node_id: "node-b",
            zone: "zone-b",
        })?,
        descriptor(NodeFixture {
            node_id: "node-c",
            zone: "zone-c",
        })?,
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
    let commit_proof = build_genesis_commit_proof(&receipt_ref)?;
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
    assert_eq!(members.len(), 3);
    assert!(!epoch_digest_ref.is_empty());
    Ok(molten_fabric_membership::live_mesh::AuthoritativeRosterEpoch {
        membership_epoch: 1,
        placement_epoch: 1,
        commit_proof,
        view: molten_fabric_membership::MembershipView {
            schema: molten_fabric_membership::MEMBERSHIP_VIEW_SCHEMA.to_owned(),
            view_id: "live-mesh-view".to_owned(),
            epoch: 1,
            source_profile_ref: profile_ref.to_owned(),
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
    })
}

fn register_test_peer(
    registry: &mut molten_fabric_membership::live_mesh::PeerProbeAuthRegistry,
    node: &str,
) -> TestResult<()> {
    registry
        .register_peer(node, b3_ref(&format!("cred-{node}"))?, format!("secret-for-{node}"))
        .map_err(|e| e.to_string())
}

pub(super) fn build_provider() -> TestResult<molten_fabric_membership::live_mesh::LiveRosterSource> {
    let profile = build_profile()?;
    let initial_epoch = build_initial_epoch(&profile.profile_ref)?;
    let mut registry = molten_fabric_membership::live_mesh::PeerProbeAuthRegistry::new("cluster-c3");
    for node in ["node-a", "node-b", "node-c"] {
        register_test_peer(&mut registry, node)?;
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
    assert_eq!(initial_epoch.view.members.len(), 3);
    assert!(liveness.unavailable_after_ticks > liveness.suspect_after_ticks);
    molten_fabric_membership::live_mesh::LiveRosterSource::new(
        profile,
        b3_ref("compat-v1")?,
        registry,
        liveness,
        initial_epoch,
    )
    .map_err(|e| e.to_string())
}

pub(super) fn two_replica_request() -> TestResult<molten_fabric_membership::PlacementRequest> {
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

pub(super) fn signed_probe(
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
