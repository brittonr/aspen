//! Shared fixtures, RAII temp-dir cleanup, and canonical receipt helpers for C1 live tests.

pub(crate) type TestResult<T> = core::result::Result<T, String>;

pub(crate) const RECEIPT_SCHEMA: &str = "molten-c1-live-mesh-test-receipt-v1";

#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct LiveTestReceipt {
    pub(crate) schema: &'static str,
    pub(crate) scenario: &'static str,
    pub(crate) initial_state: serde_json::Value,
    pub(crate) planted_fault: &'static str,
    pub(crate) observed_outcome: serde_json::Value,
    pub(crate) pass_predicate: &'static str,
    pub(crate) passed: bool,
}

pub(crate) fn record_and_verify_receipt(receipt: &LiveTestReceipt) -> TestResult<String> {
    if !receipt.passed {
        return Err(format!("receipt failed pass predicate for {}", receipt.scenario));
    }
    let encoded = serde_json::to_vec(receipt).map_err(|e| e.to_string())?;
    let receipt_ref = format!("blake3:{}", blake3::hash(&encoded).to_hex());
    if !receipt_ref.starts_with("blake3:") || receipt_ref.len() != 71 {
        return Err(format!("invalid canonical receipt ref: {receipt_ref}"));
    }
    let rendered = serde_json::to_string(receipt).map_err(|e| e.to_string())?;
    println!("c1_live_receipt scenario={} ref={receipt_ref} body={rendered}", receipt.scenario);
    Ok(receipt_ref)
}

pub(crate) struct TempDirGuard {
    path: std::path::PathBuf,
}

impl TempDirGuard {
    pub(crate) fn new(base_dir: &std::path::Path, label: &str) -> TestResult<Self> {
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let nonce = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = base_dir.join(format!("molten-c1-live-{label}-{}-{nonce}", std::process::id()));
        if path.exists() {
            std::fs::remove_dir_all(&path).map_err(|e| e.to_string())?;
        }
        std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        Ok(Self { path })
    }

    pub(crate) fn path(&self) -> &std::path::Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

pub(crate) fn loopback_zero() -> std::net::SocketAddr {
    std::net::SocketAddr::new(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), 0)
}

pub(crate) fn blake3_tag(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

pub(crate) fn make_secret_key(seed: u8) -> iroh::SecretKey {
    iroh::SecretKey::from_bytes(&[seed; molten_fabric_transport::IROH_SECRET_KEY_BYTES])
}

pub(crate) fn make_capability(seed: u8, tag: &str) -> TestResult<molten_fabric_transport::EndpointCapability> {
    molten_fabric_transport::EndpointCapability::from_secret_bytes(
        [seed; molten_fabric_transport::IROH_SECRET_KEY_BYTES],
        blake3_tag(tag),
    )
    .map_err(|e| e.to_string())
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

pub(crate) fn admit_entry(id: iroh::EndpointId, tag: &str) -> molten_fabric_transport::mesh_shell::PeerAdmission {
    molten_fabric_transport::mesh_shell::PeerAdmission {
        endpoint_id: id,
        authority: make_authority(tag),
    }
}

pub(crate) struct DirectLanSpec {
    pub(crate) max_frame_bytes: u64,
    pub(crate) max_ingress_conns: u32,
    pub(crate) max_per_peer_ops: u32,
    pub(crate) generation: u64,
    pub(crate) io_timeout_ms: u64,
}

impl DirectLanSpec {
    pub(crate) const STANDARD: Self = Self {
        max_frame_bytes: 65_536,
        max_ingress_conns: 4,
        max_per_peer_ops: 32,
        generation: 1,
        io_timeout_ms: 3_000,
    };
}

pub(crate) fn direct_lan_config(spec: DirectLanSpec) -> TestResult<molten_fabric_transport::mesh_shell::PeerHubConfig> {
    let pe = |issue: molten_fabric_transport::MeshPoolIssue| issue.code().to_owned();
    let bounds = molten_fabric_transport::MeshPoolBounds {
        capacity: molten_fabric_transport::PeerPoolCapacity::new(8).map_err(pe)?,
        stream_budget: molten_fabric_transport::StreamBudget {
            max_bidi_streams: molten_fabric_transport::BidiStreamLimit::new(64).map_err(pe)?,
            max_uni_streams: molten_fabric_transport::UniStreamLimit::new(8).map_err(pe)?,
            max_inflight_frames: molten_fabric_transport::InflightFrameLimit::new(64).map_err(pe)?,
        },
        max_frame_bytes: molten_fabric_transport::MeshFrameBytes::new(spec.max_frame_bytes).map_err(pe)?,
        idle_timeout_ms: molten_fabric_transport::MeshDurationMs::new(15_000).map_err(pe)?,
        total_timeout_ms: molten_fabric_transport::MeshDurationMs::new(30_000).map_err(pe)?,
    };
    debug_assert!(spec.max_frame_bytes > 0);
    debug_assert!(spec.max_per_peer_ops > 0);
    Ok(molten_fabric_transport::mesh_shell::PeerHubConfig {
        bounds,
        initial_generation: molten_fabric_transport::MeshGeneration::new(spec.generation).map_err(pe)?,
        profile_mode: molten_fabric_transport::mesh_shell::ProfileMode::DirectLanStrict,
        max_ingress_connections: molten_fabric_transport::PeerPoolCapacity::new(spec.max_ingress_conns).map_err(pe)?,
        max_ingress_inflight_ops: molten_fabric_transport::InflightFrameLimit::new(64).map_err(pe)?,
        max_per_peer_inflight_ops: spec.max_per_peer_ops,
        connect_timeout: std::time::Duration::from_secs(4),
        io_timeout: std::time::Duration::from_millis(spec.io_timeout_ms),
    })
}

pub(crate) async fn bind_client_mesh(
    seed: u8,
    tag: &str,
    cfg: molten_fabric_transport::mesh_shell::PeerHubConfig,
) -> TestResult<molten_fabric_transport::mesh_shell::IrohPeerMesh> {
    molten_fabric_transport::mesh_shell::IrohPeerMesh::bind(loopback_zero(), make_capability(seed, tag)?, cfg, None)
        .await
        .map_err(|e| e.to_string())
}

pub(crate) async fn bind_raw_endpoint(seed: u8) -> TestResult<iroh::Endpoint> {
    iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .dns_resolver(molten_fabric_transport::mesh_shell::build_hardened_dns_resolver())
        .portmapper_config(iroh::endpoint::PortmapperConfig::Disabled)
        .clear_ip_transports()
        .bind_addr(loopback_zero())
        .map_err(|e| e.to_string())?
        .secret_key(make_secret_key(seed))
        .bind()
        .await
        .map_err(|e| e.to_string())
}
