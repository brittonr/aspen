const CONFORMANCE_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const CLUSTER_TRUST_REF: &str = "blake3:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn mneme_recall_descriptor() -> molten_core::fabric::FabricPortDescriptor {
    molten_core::fabric::FabricPortDescriptor {
        schema: molten_core::fabric::FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
        port_id: "mneme.recall.v1".to_string(),
        version: "1.0.0".to_string(),
        class: molten_core::fabric::FabricPortClass::Execution,
        operation_classes: vec!["recall".to_string(), "explain".to_string()],
        input_schema_refs: vec!["mneme.recall.request.v1".to_string()],
        output_schema_refs: vec!["mneme.recall.response.v1".to_string()],
        authority_requirements: vec![molten_core::fabric::FabricAuthority::Execution],
        resource_requirements: vec![
            molten_core::fabric::FabricResource::Memory,
            molten_core::fabric::FabricResource::ExecutionMillis,
        ],
        determinism: molten_core::fabric::DeterminismClass::DeterministicWithRecordedInputs,
        replay: molten_core::fabric::ReplayClass::Recompute,
        implementation_profile: "mneme-memory-ext-native-v1".to_string(),
        conformance_refs: vec![CONFORMANCE_REF.to_string()],
        non_claims: molten_core::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
        enabled: true,
    }
}

fn mneme_recall_requirement() -> molten_core::fabric::FabricPortRequirement {
    molten_core::fabric::FabricPortRequirement {
        port_id: "mneme.recall.v1".to_string(),
        version: "1.0.0".to_string(),
        class: molten_core::fabric::FabricPortClass::Execution,
        operation_classes: vec!["recall".to_string()],
        input_schema_refs: vec!["mneme.recall.request.v1".to_string()],
        output_schema_refs: vec!["mneme.recall.response.v1".to_string()],
        allowed_authorities: vec![molten_core::fabric::FabricAuthority::Execution],
        available_resources: vec![
            molten_core::fabric::FabricResource::Memory,
            molten_core::fabric::FabricResource::ExecutionMillis,
        ],
        expected_determinism: molten_core::fabric::DeterminismClass::DeterministicWithRecordedInputs,
        expected_replay: molten_core::fabric::ReplayClass::Recompute,
        expected_profile: "mneme-memory-ext-native-v1".to_string(),
    }
}

fn sample_config() -> molten_node_host::local_personal::LocalPersonalConfig {
    molten_node_host::local_personal::LocalPersonalConfig {
        node_id: "personal-vault-local".to_string(),
        owner_uid: None,
        session_ttl_ticks: 8,
        port_descriptors: vec![mneme_recall_descriptor()],
    }
}

#[test]
fn local_personal_node_bootstraps_0600_root_starts_fast_and_delegates_via_peercred() {
    let temp = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("tempdir");
    let root = molten_node_host::node_state::DirectoryRoot::from_dir(temp.try_clone().expect("clone dir"));
    root.create_layout().expect("layout");

    let mut node = molten_node_host::local_personal::LocalPersonalInstance::open(&root, sample_config())
        .expect("open personal node");
    let metrics = node.startup_metrics();
    assert!(metrics.bootstrapped_trust_root);
    assert!(!metrics.recovered_logical_tick);
    assert_eq!(metrics.raft_quorum_wait_ms, 0);
    assert!(
        metrics.elapsed < std::time::Duration::from_millis(50),
        "cold start exceeded 50 ms budget: {:?}",
        metrics.elapsed
    );
    eprintln!(
        "LOCAL_PERSONAL_NODE_COLD_START_US={} (bootstrapped={})",
        metrics.elapsed.as_micros(),
        metrics.bootstrapped_trust_root
    );

    // Trust root file must be strictly 0600.
    let secrets = root.secrets().expect("secrets scope");
    let mode = secrets
        .unix_mode(
            &molten_node_host::node_state::RelativePath::parse("local-personal-trust-root.v1").expect("rel path"),
        )
        .expect("unix mode")
        .expect("mode present");
    assert_eq!(mode & 0o777, 0o600);

    // Real UnixStream::pair SO_PEERCRED delegation succeeds for local UID.
    #[cfg(unix)]
    {
        let (client, _server) = std::os::unix::net::UnixStream::pair().expect("unix stream pair");
        let delegation = node
            .delegate_unix_peer(&client, &mneme_recall_requirement(), &["project:notes".to_string()])
            .expect("peercred delegation");
        assert_eq!(delegation.bound_uid, node.owner_uid());
        assert_eq!(delegation.binding.key.port_id, "mneme.recall.v1");
        node.verify_session(&delegation, node.owner_uid()).expect("valid session verifies");

        // Foreign UID refused fail-closed.
        let foreign_uid = node.owner_uid().wrapping_add(1);
        assert!(
            node.delegate_for_uid(foreign_uid, &mneme_recall_requirement(), &["project:notes".to_string()])
                .is_err()
        );
        assert!(node.verify_session(&delegation, foreign_uid).is_err());

        // Revocation invalidates session immediately.
        node.revoke_session(&delegation.token_ref);
        assert!(node.verify_session(&delegation, node.owner_uid()).is_err());
    }

    // Wrong profile / version fails closed against fabric-port-descriptor-v1 contract.
    let mut bad_req = mneme_recall_requirement();
    bad_req.expected_profile = "silent-fallback-profile".to_string();
    assert!(node.delegate_for_uid(node.owner_uid(), &bad_req, &["project:notes".to_string()]).is_err());

    // Cluster upgrade handoff preserves exact descriptors and logical tick.
    let handoff = node.export_cluster_upgrade_handoff(CLUSTER_TRUST_REF).expect("upgrade handoff");
    assert_eq!(handoff.prior_local_trust_root_ref, node.trust_root_ref());
    assert_eq!(handoff.logical_tick, node.logical_tick());
    assert_eq!(handoff.descriptors.len(), 1);
}

#[test]
fn local_personal_node_crash_recovery_preserves_trust_root_and_monotonic_ticks() {
    let temp = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("tempdir");
    let root = molten_node_host::node_state::DirectoryRoot::from_dir(temp.try_clone().expect("clone dir"));
    root.create_layout().expect("layout");

    let mut first =
        molten_node_host::local_personal::LocalPersonalInstance::open(&root, sample_config()).expect("first open");
    let root_ref = first.trust_root_ref().to_string();
    let owner_uid = first.owner_uid();
    let delegation = first
        .delegate_for_uid(owner_uid, &mneme_recall_requirement(), &["project:notes".to_string()])
        .expect("first delegation");
    let tick_before_crash = first.advance_tick().expect("advance tick");
    drop(first);

    // Simulate interrupted stage file left behind by a crash.
    let ledger = root.ledger().expect("ledger");
    ledger
        .write(
            &molten_node_host::node_state::RelativePath::parse(".local-personal-logical-tick.v1.stage-99999-0")
                .expect("stage path"),
            b"corrupt-partial",
        )
        .expect("write stale stage");

    // Reopen recovers exact trust root, monotonic tick, and cold start < 50 ms.
    let mut second =
        molten_node_host::local_personal::LocalPersonalInstance::open(&root, sample_config()).expect("recovered open");
    let metrics = second.startup_metrics();
    assert!(!metrics.bootstrapped_trust_root);
    assert!(metrics.recovered_logical_tick);
    assert!(metrics.elapsed < std::time::Duration::from_millis(50));
    eprintln!(
        "LOCAL_PERSONAL_NODE_WARM_RESTART_US={} (recovered_tick={})",
        metrics.elapsed.as_micros(),
        second.logical_tick()
    );
    assert_eq!(second.trust_root_ref(), root_ref);
    assert_eq!(second.logical_tick(), tick_before_crash);
    second
        .verify_session(&delegation, owner_uid)
        .expect("delegation still valid across restart before expiry");

    // Advancing past TTL expires the delegated session fail-closed.
    for _ in 0..10 {
        let _ = second.advance_tick().expect("tick");
    }
    assert!(second.verify_session(&delegation, owner_uid).is_err());
    drop(second);

    // Tampering with trust root permissions (0644) refuses startup fail-closed.
    #[cfg(unix)]
    {
        use cap_std::fs::PermissionsExt;
        let id_dir =
            temp.open_dir(molten_node_host::node_state::NamespaceKind::Secrets.as_str()).expect("identity dir");
        id_dir
            .set_permissions("local-personal-trust-root.v1", cap_std::fs::Permissions::from_mode(0o644))
            .expect("loosen mode");
        assert!(
            molten_node_host::local_personal::LocalPersonalInstance::open(&root, sample_config()).is_err(),
            "loose 0644 permissions on local trust root must fail closed"
        );
    }
}
