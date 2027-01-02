//! Shared fixtures and mesh helpers for `zero_trust_revocation_and_pq` integration tests.

use molten_fabric_transport::revocation_lane::RevocationClockPort;

pub(crate) const AUTHORITY_NODE: &str = "aspen-authority";
pub(crate) const NS_PERSONAL: &str = "continuity.personal.britton";
pub(crate) const SIG_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(crate) const LEAN_DIGEST: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";

pub(crate) struct LiveTestClock {
    pub(crate) origin: std::time::Instant,
    pub(crate) now: fn() -> std::time::Instant,
}

impl RevocationClockPort for LiveTestClock {
    fn now_ms(&self) -> u64 {
        let elapsed = (self.now)().saturating_duration_since(self.origin);
        elapsed.as_secs().saturating_mul(1_000).saturating_add(u64::from(elapsed.subsec_millis()))
    }
}

pub(crate) fn loopback_zero() -> std::net::SocketAddr {
    std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0)
}

pub(crate) fn blake3_tag(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

pub(crate) fn make_capability(seed: u8, tag: &str) -> Result<molten_fabric_transport::EndpointCapability, String> {
    molten_fabric_transport::EndpointCapability::from_secret_bytes(
        [seed; molten_fabric_transport::IROH_SECRET_KEY_BYTES],
        blake3_tag(tag),
    )
    .map_err(|e| format!("endpoint capability: {e}"))
}

pub(crate) fn make_authority(tag: &str) -> molten_fabric_transport::PeerIdentityRefs {
    molten_fabric_transport::PeerIdentityRefs {
        transport_identity_ref: blake3_tag(&format!("transport-{tag}")),
        membership_ref: Some(blake3_tag(&format!("member-{tag}"))),
        application_principal_ref: Some(blake3_tag(&format!("principal-{tag}"))),
        trust_decision_ref: Some(blake3_tag(&format!("trust-{tag}"))),
        capability_authority_ref: Some(blake3_tag(&format!("ucan-{tag}"))),
        bootstrap_policy_ref: None,
    }
}

pub(crate) fn direct_lan_config() -> Result<molten_fabric_transport::mesh_shell::PeerHubConfig, String> {
    Ok(molten_fabric_transport::mesh_shell::PeerHubConfig {
        bounds: molten_fabric_transport::MeshPoolBounds {
            capacity: molten_fabric_transport::PeerPoolCapacity::new(8).map_err(|e| format!("cap: {e:?}"))?,
            stream_budget: molten_fabric_transport::StreamBudget {
                max_bidi_streams: molten_fabric_transport::BidiStreamLimit::new(32)
                    .map_err(|e| format!("bidi: {e:?}"))?,
                max_uni_streams: molten_fabric_transport::UniStreamLimit::new(8).map_err(|e| format!("uni: {e:?}"))?,
                max_inflight_frames: molten_fabric_transport::InflightFrameLimit::new(64)
                    .map_err(|e| format!("inflight: {e:?}"))?,
            },
            max_frame_bytes: molten_fabric_transport::MeshFrameBytes::new(65_536)
                .map_err(|e| format!("max frame: {e:?}"))?,
            idle_timeout_ms: molten_fabric_transport::MeshDurationMs::new(15_000)
                .map_err(|e| format!("idle: {e:?}"))?,
            total_timeout_ms: molten_fabric_transport::MeshDurationMs::new(30_000)
                .map_err(|e| format!("total: {e:?}"))?,
        },
        initial_generation: molten_fabric_transport::MeshGeneration::new(1).map_err(|e| format!("gen 1: {e:?}"))?,
        profile_mode: molten_fabric_transport::mesh_shell::ProfileMode::DirectLanStrict,
        max_ingress_connections: molten_fabric_transport::PeerPoolCapacity::new(8)
            .map_err(|e| format!("ingress cap: {e:?}"))?,
        max_ingress_inflight_ops: molten_fabric_transport::InflightFrameLimit::new(32)
            .map_err(|e| format!("inflight ops: {e:?}"))?,
        max_per_peer_inflight_ops: 8,
        connect_timeout: std::time::Duration::from_secs(4),
        io_timeout: std::time::Duration::from_millis(800),
    })
}

pub(crate) fn setup_continuity_replica(
    cap_id: &str,
) -> Result<
    (
        molten_node_host::continuity_dataspace::ContinuityReplica,
        molten_node_host::continuity_dataspace::ContinuityAssertionEnvelope,
        String,
    ),
    String,
> {
    let mut replica = molten_node_host::continuity_dataspace::ContinuityReplica::new();
    replica
        .admit_namespace(
            molten_node_host::continuity_dataspace::ContinuityNamespaceDescriptor::standard(
                molten_node_host::continuity_dataspace::StandardNamespaceInput {
                    namespace_id: NS_PERSONAL,
                    owning_extension: "onix-mesh-ext",
                    active_generation: 1,
                    capability_scope: "cap.continuity.personal",
                    max_lease_ttl_ticks: 900,
                },
            )
            .with_authority_node(AUTHORITY_NODE),
        )
        .map_err(|e| format!("admit personal namespace: {e:?}"))?;
    replica
        .admit_peer_grant(
            molten_node_host::continuity_dataspace::ContinuityPeerGrant::standard(
                "tile-desktop",
                "sess-tile",
                NS_PERSONAL,
                cap_id,
                900,
            ),
            10,
        )
        .map_err(|e| format!("admit peer grant: {e:?}"))?;
    let val = molten_preserves_shell::record("WorkspaceContinuityAssertion", vec![molten_preserves_shell::string(
        "opaque-workspace-state-v1",
    )]);
    let packed_bytes =
        molten_preserves_shell::canonical_bytes(&val).map_err(|e| format!("canonical preserves bytes: {e}"))?;
    let assertion_env = molten_node_host::continuity_dataspace::ContinuityAssertionEnvelope {
        namespace_id: NS_PERSONAL.to_owned(),
        schema_ref: molten_core::fabric::CONTINUITY_ASSERTION_SCHEMA_REF.to_owned(),
        origin_node: String::from("tile-desktop"),
        owner_session: String::from("sess-tile"),
        service_generation: 1,
        lease_epoch: 1,
        lease_expires_tick: 900,
        capability_id: cap_id.to_owned(),
        packed_bytes,
    };
    let admitted = replica
        .admit_assertion("tile-desktop", &assertion_env, 100)
        .map_err(|e| format!("admit continuity assertion: {e:?}"))?;
    assert_eq!(replica.active_assertion_count(NS_PERSONAL), 1);
    debug_assert!(!admitted.assertion_ref.is_empty());
    Ok((replica, assertion_env, admitted.assertion_ref))
}
