//! Shared fixtures for `mesh_shell` live positive and planted negative tests.

mod concurrent;
mod faults;
mod pool;
mod relay;
mod sealed;

use super::*;

pub(super) fn loopback_zero() -> std::net::SocketAddr {
    std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0)
}

pub(super) fn blake3_tag(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

pub(super) fn make_capability(seed: u8, tag: &str) -> EndpointCapability {
    EndpointCapability::from_secret_bytes([seed; IROH_SECRET_KEY_BYTES], blake3_tag(tag)).expect("capability")
}

pub(super) fn make_secret_key(seed: u8) -> iroh::SecretKey {
    iroh::SecretKey::from_bytes(&[seed; IROH_SECRET_KEY_BYTES])
}

pub(super) fn make_authority(tag: &str) -> PeerIdentityRefs {
    PeerIdentityRefs {
        transport_identity_ref: blake3_tag(&format!("transport-{tag}")),
        membership_ref: Some(blake3_tag(&format!("member-{tag}"))),
        application_principal_ref: Some(blake3_tag(&format!("principal-{tag}"))),
        trust_decision_ref: Some(blake3_tag(&format!("trust-{tag}"))),
        capability_authority_ref: Some(blake3_tag(&format!("ucan-{tag}"))),
        bootstrap_policy_ref: None,
    }
}

pub(super) fn make_bounds() -> MeshPoolBounds {
    MeshPoolBounds {
        capacity: PeerPoolCapacity::new(8).expect("capacity"),
        stream_budget: StreamBudget {
            max_bidi_streams: BidiStreamLimit::new(32).expect("bidi"),
            max_uni_streams: UniStreamLimit::new(8).expect("uni"),
            max_inflight_frames: InflightFrameLimit::new(64).expect("inflight"),
        },
        max_frame_bytes: MeshFrameBytes::new(65_536).expect("max frame"),
        idle_timeout_ms: MeshDurationMs::new(15_000).expect("idle"),
        total_timeout_ms: MeshDurationMs::new(30_000).expect("total"),
    }
}

pub(super) fn direct_lan_config(max_ingress_conns: u32, io_timeout_ms: u64) -> PeerHubConfig {
    PeerHubConfig {
        bounds: make_bounds(),
        initial_generation: MeshGeneration::new(1).expect("gen 1"),
        profile_mode: ProfileMode::DirectLanStrict,
        max_ingress_connections: PeerPoolCapacity::new(max_ingress_conns).expect("ingress cap"),
        max_ingress_inflight_ops: InflightFrameLimit::new(32).expect("inflight ops"),
        max_per_peer_inflight_ops: 8,
        connect_timeout: std::time::Duration::from_secs(4),
        io_timeout: std::time::Duration::from_millis(io_timeout_ms),
    }
}

pub(super) struct AdmittedPairSpec {
    pub(super) srv_seed: u8,
    pub(super) cli_seed: u8,
    pub(super) max_conns: u32,
    pub(super) io_timeout_ms: u64,
}

pub(super) async fn bind_admitted_pair(spec: AdmittedPairSpec) -> (IrohPeerMesh, IrohPeerMesh) {
    let server = IrohPeerMesh::bind(
        loopback_zero(),
        make_capability(spec.srv_seed, "srv"),
        direct_lan_config(spec.max_conns, spec.io_timeout_ms),
        None,
    )
    .await
    .expect("bind server");
    let client = IrohPeerMesh::bind(
        loopback_zero(),
        make_capability(spec.cli_seed, "cli"),
        direct_lan_config(spec.max_conns, spec.io_timeout_ms),
        None,
    )
    .await
    .expect("bind client");
    server
        .admit_peer(PeerAdmission {
            endpoint_id: client.local_endpoint_id(),
            authority: make_authority("cli"),
        })
        .expect("admit client");
    client
        .admit_peer(PeerAdmission {
            endpoint_id: server.local_endpoint_id(),
            authority: make_authority("srv"),
        })
        .expect("admit server");
    debug_assert_ne!(server.local_endpoint_id(), client.local_endpoint_id());
    debug_assert_ne!(server.local_addr(), client.local_addr());
    (server, client)
}

pub(super) fn make_relay_descriptor() -> MeshRelayProfileDescriptor {
    MeshRelayProfileDescriptor {
        profile_id: MESH_RELAY_PROFILE_ID.to_owned(),
        relay_mode: RelayModeSelection::OperatorAllowlistOnly,
        discovery_mode: DiscoveryModeSelection::PerScopeEncryptedSignedHintsOnly,
        secondary_plaintext_policy: SecondaryPlaintextChannelPolicy::Prohibited,
        zero_rtt_policy: ZeroRttPolicy::Denied,
        max_clock_skew_ms: HintClockSkewMs::new(5_000).expect("skew"),
        max_hint_ttl_ms: HintTtlMs::new(60_000).expect("ttl"),
        max_addrs_per_hint: HintAddrLimit::new(4).expect("addrs"),
    }
}

pub(super) fn make_operator_allowlist() -> (OperatorRelayAllowlist, OperatorRelayUrl) {
    let url = OperatorRelayUrl::parse("https://relay.operator.internal:8443").expect("operator relay url");
    let allowlist = OperatorRelayAllowlist::new(&blake3_tag("operator-authority"), &[RelayAllowlistEntry {
        url: url.clone(),
        relay_identity_ref: blake3_tag("relay-identity-1"),
    }])
    .expect("allowlist");
    (allowlist, url)
}
