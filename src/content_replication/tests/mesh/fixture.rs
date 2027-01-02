use basalt::ucan::TokenSigner;

use super::super::*;

const LARGE_REPLICATION_BYTES: usize = 1_100 * 1_024;
const VERIFY_TIME_SECS: u64 = 150;
const LIVE_TIMEOUT_SECS: u64 = 15;

fn unique_dir(label: &str) -> std::path::PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nonce = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("molten-live-repl-{label}-{}-{nonce}", std::process::id()));
    if path.exists() {
        std::fs::remove_dir_all(&path).expect("remove stale live repl dir");
    }
    std::fs::create_dir_all(&path).expect("create live repl dir");
    path
}

fn payload_bytes(len: usize, seed: u8) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(len);
    for idx in 0..len {
        bytes.push(u8::try_from(idx.wrapping_mul(29).wrapping_add(usize::from(seed)) & 0xFF).expect("masked byte"));
    }
    bytes
}

fn pooled_manifest(content_ref: &str, encoded_bytes: u64) -> Manifest {
    let mut base = manifest();
    base.resources.max_transfer_bytes = encoded_bytes.saturating_mul(4);
    base.contents = vec![ReplicaRule {
        content_ref: content_ref.to_owned(),
        manifest_ref: digest('8'),
        encoded_bytes,
        protected: true,
        transform_ref: Some(digest('9')),
        cleanup_authority_ref: Some(digest('a')),
    }];
    base
}

fn pooled_gate(client_id: iroh::EndpointId, blob_ref: &str) -> crate::content_store_adapter::BasaltBlobGate {
    let issuer_seed = [51u8; 32];
    let holder_seed = [52u8; 32];
    let issuer = basalt::ucan::Ed25519InMemorySigner::from_seed_bytes(issuer_seed);
    let holder = basalt::ucan::Ed25519InMemorySigner::from_seed_bytes(holder_seed);
    let issuer_did = issuer.issuer().expect("issuer DID").as_str().to_owned();
    let issuer_key = ed25519_dalek::SigningKey::from_bytes(&issuer_seed).verifying_key().to_bytes();
    let holder_did = holder.issuer().expect("holder DID").as_str().to_owned();
    let holder_key = ed25519_dalek::SigningKey::from_bytes(&holder_seed).verifying_key().to_bytes();
    let audience = basalt::ucan::AudienceDid::from(holder.issuer().expect("holder audience"));
    let caps = basalt::ucan::CapabilitySet::new(vec![
        basalt::ucan::CapabilityDocument::new(
            format!("{}{blob_ref}", crate::content_store_adapter::BLOB_PROVIDER_RESOURCE_PREFIX),
            crate::content_store_adapter::BLOB_PROVIDER_ABILITY.to_owned(),
        )
        .expect("cap"),
    ])
    .expect("cap set");
    let token = basalt::ucan::issue_token_with_signer(
        &issuer,
        &audience,
        &caps,
        &basalt::ucan::ProofReferences::empty(),
        basalt::ucan::TokenTimeBounds::new(100, 200).expect("bounds"),
    )
    .expect("token");
    debug_assert!(!blob_ref.is_empty());
    debug_assert!(!token.as_str().is_empty());
    crate::content_store_adapter::BasaltBlobGate::new(crate::content_store_adapter::BasaltBlobPolicyInput {
        policy_json: crate::content_store_adapter::default_blob_policy_json().to_owned(),
        trusted_issuer_did: issuer_did,
        trusted_issuer_key: issuer_key,
        verification_time_secs: VERIFY_TIME_SECS,
        grants: vec![crate::content_store_adapter::PeerBlobGrant {
            endpoint_id: client_id,
            holder_did,
            holder_key,
            compact_token: token.as_str().to_owned(),
            proof_tokens: Vec::new(),
        }],
        revoked_proof_refs: Vec::new(),
        allowed_blob_refs: None,
    })
    .expect("gate")
}

pub(super) struct PooledClusterHarness {
    pub(super) dir_a: std::path::PathBuf,
    pub(super) dir_b: std::path::PathBuf,
    pub(super) provider_a: crate::content_store_adapter::DurableBlobNode,
    pub(super) provider_b: crate::content_store_adapter::DurableBlobNode,
    pub(super) client_endpoint: iroh::Endpoint,
    pub(super) manifest: Manifest,
    pub(super) payload: Vec<u8>,
    pub(super) content_ref: String,
    pub(super) adapter: PooledTransferDriver,
    pub(super) content_port: PooledStorePort,
}

impl PooledClusterHarness {
    pub(super) async fn start(label: &str, seed_delta: u8) -> Self {
        let payload = payload_bytes(LARGE_REPLICATION_BYTES, seed_delta);
        let content_ref = crate::codec::content_ref_from_bytes(&payload);
        let dir_a = unique_dir(&format!("{label}-a"));
        let dir_b = unique_dir(&format!("{label}-b"));
        let client_endpoint = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
            .secret_key(iroh::SecretKey::from_bytes(&[60u8.wrapping_add(seed_delta); 32]))
            .relay_mode(iroh::RelayMode::Disabled)
            .bind()
            .await
            .expect("client endpoint");
        let provider_a =
            start_provider(&dir_a, client_endpoint.id(), &content_ref, 70u8.wrapping_add(seed_delta)).await;
        let provider_b =
            start_provider(&dir_b, client_endpoint.id(), &content_ref, 80u8.wrapping_add(seed_delta)).await;
        let published = provider_a.publish_blob(Some(&content_ref), &payload).expect("publish on A");
        assert!(published.exceeds_control_frame_bound);
        debug_assert_eq!(published.byte_len, payload.len() as u64);
        let manifest = pooled_manifest(&content_ref, published.byte_len);
        let peers = vec![
            PooledPeerBinding {
                peer_id: "peer-a".to_owned(),
                fault_domain: "zone-a".to_owned(),
                endpoint_addr: provider_a.endpoint_addr().clone(),
                store: std::sync::Arc::clone(provider_a.store()),
            },
            PooledPeerBinding {
                peer_id: "peer-b".to_owned(),
                fault_domain: "zone-b".to_owned(),
                endpoint_addr: provider_b.endpoint_addr().clone(),
                store: std::sync::Arc::clone(provider_b.store()),
            },
        ];
        let adapter = PooledTransferDriver::open(PooledTransferConfig {
            manifest: manifest.clone(),
            peers: peers.clone(),
            client_endpoint: client_endpoint.clone(),
            runtime: tokio::runtime::Handle::current(),
            max_blob_bytes: crate::blocks::DEFAULT_MAX_BLOB_BYTES,
            timeout: std::time::Duration::from_secs(LIVE_TIMEOUT_SECS),
        })
        .expect("live mesh adapter");
        let content_port = PooledStorePort::new(peers);
        Self {
            dir_a,
            dir_b,
            provider_a,
            provider_b,
            client_endpoint,
            manifest,
            payload,
            content_ref,
            adapter,
            content_port,
        }
    }

    pub(super) fn run_reconcile(&mut self, facts: &mut FactPorts, effects: &mut EffectPorts) -> ReconcileOutcome {
        let instance = active(self.manifest.clone(), facts);
        reconcile(instance, conformance_ports(facts, effects, &mut self.content_port, &mut self.adapter))
            .expect("live mesh reconcile")
    }

    pub(super) async fn shutdown(self) {
        self.provider_a.shutdown().await.expect("shutdown A");
        self.provider_b.shutdown().await.expect("shutdown B");
        self.client_endpoint.close().await;
        std::fs::remove_dir_all(&self.dir_a).expect("remove dir A");
        std::fs::remove_dir_all(&self.dir_b).expect("remove dir B");
    }
}

async fn start_provider(
    dir: &std::path::Path,
    client_id: iroh::EndpointId,
    content_ref: &str,
    key_byte: u8,
) -> crate::content_store_adapter::DurableBlobNode {
    let access = crate::content_store_adapter::ProviderAccessGate::basalt_ucan(pooled_gate(client_id, content_ref));
    let root = crate::node_state::DirectoryRoot::open(dir).expect("open provider root");
    crate::content_store_adapter::DurableBlobNode::start_from_node_state(
        &root,
        crate::content_store_adapter::DurableBlobNodeConfig {
            max_blob_bytes: crate::blocks::DEFAULT_MAX_BLOB_BYTES,
            secret_key: iroh::SecretKey::from_bytes(&[key_byte; 32]),
            access_gate: access,
            path_policy: crate::content_store_adapter::BulkStreamPathPolicy::DirectOnly,
        },
    )
    .await
    .expect("start provider")
}

pub(super) fn pooled_facts_and_effects(manifest: &Manifest) -> (FactPorts, EffectPorts) {
    let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut facts = FactPorts::admitted(&events);
    let capacity_bytes = manifest.resources.max_transfer_bytes;
    for peer in &mut facts.membership.peers {
        peer.capacity_bytes = capacity_bytes;
    }
    let effects = EffectPorts::admitted(manifest, &events);
    (facts, effects)
}
