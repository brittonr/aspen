// Maximum-width snapshot admission must precede service effects.
fn maximum_width_snapshot(retention: u64) -> crate::fabric_consistency::raft::ReplicaMessage {
    let mut snapshot = crate::fabric_consistency::raft::ReplicaSnapshot {
        snapshot_ref: String::new(),
        group_binding_ref: super::reference("group"),
        membership_ref: super::reference("membership"),
        config_epoch: u64::MAX,
        fencing_epoch: u64::MAX,
        last_included_index: u64::MAX,
        last_included_term: u64::MAX,
        application_state_ref: super::reference("application-state"),
        completed_requests: (0..retention)
            .map(|offset| (super::reference(&format!("long-running-request-{offset}")), u64::MAX - offset))
            .collect(),
    };
    snapshot.snapshot_ref = crate::fabric_consistency::raft::snapshot_ref(&snapshot).unwrap();
    let leader = "a".repeat(256);
    debug_assert_eq!(snapshot.completed_requests.len() as u64, retention);
    debug_assert!(!snapshot.snapshot_ref.is_empty());
    crate::fabric_consistency::raft::replica_message(&crate::fabric_consistency::raft::ReplicaMessageEnvelope {
        group_binding_ref: snapshot.group_binding_ref.clone(),
        service_generation: u64::MAX,
        from: leader.clone(),
        to: "b".repeat(256),
        message: crate::fabric_consistency::raft::Message::InstallSnapshot {
            term: u64::MAX,
            leader_id: leader,
            snapshot: Box::new(snapshot),
            config_epoch: u64::MAX,
            fencing_epoch: u64::MAX,
        },
    })
    .unwrap()
}

// r[verify molten.consensus.bounded_request_dedup]
#[test]
fn snapshot_frame_admission_honors_maximum_width_encoded_boundary() {
    let output = super::super::materialize(super::input()).unwrap();
    let profile = output.configurations["node-1"].replica.decode();
    let message = maximum_width_snapshot(profile.request_retention_entries);
    let bytes = u64::try_from(message.bytes.len()).unwrap();
    super::super::super::setup::snapshot::admit(&profile, bytes).unwrap();
    assert!(super::super::super::setup::snapshot::admit(&profile, bytes - 1).is_err());
    let mut larger = profile.clone();
    larger.request_retention_entries += 1;
    assert!(super::super::super::setup::snapshot::admit(&larger, bytes).is_err());
    let config = &output.configurations["node-1"];
    let transport = config.transport.profile.clone().into_profile().unwrap();
    let protocol = config.transport.protocol.clone().into_descriptor(&transport).unwrap();
    assert!(bytes <= protocol.framing.max_frame_bytes);
    assert_eq!(
        crate::fabric_consistency::raft::parse_replica_message(&message.bytes).unwrap().message.term(),
        u64::MAX
    );
}

// r[verify molten.consensus.bounded_request_dedup]
#[test]
fn incompatible_configurable_retention_is_denied_before_runtime_effects() {
    let input = super::input();
    let group = input.group.open(&input.mechanisms.registration_authority_ref).unwrap();
    let output = super::super::materialize(input).unwrap();
    let mut config = output.configurations["node-1"].clone();
    let transport = config.transport.profile.clone().into_profile().unwrap();
    let protocol = config.transport.protocol.clone().into_descriptor(&transport).unwrap();
    // 700 references alone fit: this denial must account for the real completed-request records,
    // maximum-width positions, snapshot and outer envelope, not just reference bytes.
    for retention in [700, 1024] {
        config.replica.request_retention_entries = retention;
        let mut definition = serde_json::to_value(&config.replica).unwrap();
        definition.as_object_mut().unwrap().remove("profile_ref");
        config.replica.profile_ref = super::super::identity(&serde_json::json!({
            "schema": "molten.experimental-replica-definition.v1", "profile": definition
        }))
        .unwrap();
        let encoded = maximum_width_snapshot(retention);
        assert!(u64::try_from(encoded.bytes.len()).unwrap() > protocol.framing.max_frame_bytes);
        let error = super::super::validation::configuration(&config, &group).unwrap_err();
        assert!(error.to_string().contains("snapshot retention window exceeds the admitted protocol frame bound"));
    }
}

fn unicast_admission(address: &str) -> Option<crate::fabric_transport::UnicastBindAdmission> {
    Some(crate::fabric_transport::UnicastBindAdmission {
        bind_addr: address.parse().unwrap(),
        admission_ref: super::reference("unicast-bind"),
    })
}

fn transport_capability() -> crate::fabric_transport::EndpointCapability {
    crate::fabric_transport::EndpointCapability::from_secret_bytes([7; 32], super::reference("transport-capability"))
        .unwrap()
}

// `Transport::open` derives its capability through `admitted` before `Listener::bind`, so each
// denial here happens before any socket binds.
// r[verify molten.consensus.live_service_unicast_bind]
#[test]
fn signed_unicast_bind_must_match_the_transport_sockets() {
    let output = super::super::materialize(super::input()).unwrap();
    let mut transport = output.configurations.values().next().unwrap().transport.clone();
    let unicast: std::net::SocketAddr = "10.0.0.2:7400".parse().unwrap();
    assert!(transport.unicast_bind.is_none());
    let loopback_only = transport.admitted(transport_capability()).unwrap();
    assert!(!loopback_only.permits_listener_bind(unicast), "no signed admission stays loopback-only");
    transport.bind_addr = unicast;
    transport.client_bind_addr = "10.0.0.2:7600".parse().unwrap();
    transport.unicast_bind = unicast_admission("10.0.0.2:7400");
    let admitted = transport.admitted(transport_capability()).unwrap();
    assert!(admitted.permits_listener_bind(unicast));
    assert!(admitted.permits_client_bind(transport.client_bind_addr));
    let mut other_ip = transport.clone();
    other_ip.unicast_bind = unicast_admission("10.0.0.3:7400");
    let mut other_port = transport.clone();
    other_port.unicast_bind = unicast_admission("10.0.0.2:7401");
    let mut other_client = transport.clone();
    other_client.client_bind_addr = "10.0.0.4:7600".parse().unwrap();
    for denied in [other_ip, other_port, other_client] {
        let error = denied.admitted(transport_capability()).unwrap_err().to_string();
        assert!(error.contains("differs from the configured listener or client address"), "{error}");
    }
}

// r[verify molten.consensus.live_service_unicast_bind]
#[test]
fn unsound_unicast_admission_is_denied_before_signing() {
    let mut loopback = super::input();
    loopback.nodes[0].unicast_bind_ref = Some(super::reference("unicast-bind"));
    let mut malformed = super::input();
    malformed.nodes[0].bind_addr = "10.0.0.2:7400".parse().unwrap();
    malformed.nodes[0].client_bind_addr = "10.0.0.2:7600".parse().unwrap();
    malformed.nodes[0].unicast_bind_ref = Some("not-a-reference".into());
    let mut split = malformed.clone();
    split.nodes[0].unicast_bind_ref = Some(super::reference("unicast-bind"));
    split.nodes[0].client_bind_addr = "10.0.0.4:7600".parse().unwrap();
    let mut scoped = malformed.clone();
    scoped.nodes[0].unicast_bind_ref = Some(super::reference("unicast-bind"));
    scoped.nodes[0].bind_addr = "[2001:db8::7%2]:7400".parse().unwrap();
    scoped.nodes[0].client_bind_addr = "[2001:db8::7]:7600".parse().unwrap();
    for denied in [loopback, malformed, split, scoped] {
        assert!(super::super::materialize(denied).is_err());
    }
}
