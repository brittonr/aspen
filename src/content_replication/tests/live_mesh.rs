//! Positive and planted-negative verification for `LiveMeshTransferAdapter` over
//! handle-rooted durable `/iroh-bytes/4` streaming and strict post-submission uncertainty.

use basalt::ucan::TokenSigner;

use super::*;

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
        bytes.push((idx.wrapping_mul(29).wrapping_add(usize::from(seed)) & 0xFF) as u8);
    }
    bytes
}

fn live_manifest(content_ref: &str, encoded_bytes: u64) -> Manifest {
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

fn live_gate(client_id: iroh::EndpointId, blob_ref: &str) -> crate::content_store_adapter::BasaltBlobGate {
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

struct LiveClusterFixture {
    dir_a: std::path::PathBuf,
    dir_b: std::path::PathBuf,
    provider_a: crate::content_store_adapter::DurableBlobNode,
    provider_b: crate::content_store_adapter::DurableBlobNode,
    client_endpoint: iroh::Endpoint,
    manifest: Manifest,
    payload: Vec<u8>,
    content_ref: String,
    adapter: LiveMeshTransferAdapter,
    content_port: LiveMeshContentPort,
}

impl LiveClusterFixture {
    async fn start(label: &str, seed_offset: u8) -> Self {
        let payload = payload_bytes(LARGE_REPLICATION_BYTES, seed_offset);
        let content_ref = crate::codec::content_ref_from_bytes(&payload);
        let dir_a = unique_dir(&format!("{label}-a"));
        let dir_b = unique_dir(&format!("{label}-b"));
        let client_endpoint = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
            .secret_key(iroh::SecretKey::from_bytes(&[60u8.wrapping_add(seed_offset); 32]))
            .relay_mode(iroh::RelayMode::Disabled)
            .bind()
            .await
            .expect("client endpoint");
        let access_a = crate::content_store_adapter::ProviderAccessGate::basalt_ucan(live_gate(
            client_endpoint.id(),
            &content_ref,
        ));
        let access_b = crate::content_store_adapter::ProviderAccessGate::basalt_ucan(live_gate(
            client_endpoint.id(),
            &content_ref,
        ));
        let root_a = crate::node_state::DirectoryRoot::open(&dir_a).expect("root A");
        let root_b = crate::node_state::DirectoryRoot::open(&dir_b).expect("root B");
        let provider_a = crate::content_store_adapter::DurableBlobNode::start_from_node_state(
            &root_a,
            crate::content_store_adapter::DurableBlobNodeConfig {
                max_blob_bytes: crate::blocks::DEFAULT_MAX_BLOB_BYTES,
                secret_key: iroh::SecretKey::from_bytes(&[70u8.wrapping_add(seed_offset); 32]),
                access_gate: access_a,
                path_policy: crate::content_store_adapter::BulkStreamPathPolicy::DirectOnly,
            },
        )
        .await
        .expect("provider A");
        let provider_b = crate::content_store_adapter::DurableBlobNode::start_from_node_state(
            &root_b,
            crate::content_store_adapter::DurableBlobNodeConfig {
                max_blob_bytes: crate::blocks::DEFAULT_MAX_BLOB_BYTES,
                secret_key: iroh::SecretKey::from_bytes(&[80u8.wrapping_add(seed_offset); 32]),
                access_gate: access_b,
                path_policy: crate::content_store_adapter::BulkStreamPathPolicy::DirectOnly,
            },
        )
        .await
        .expect("provider B");
        let published = provider_a.publish_blob(Some(&content_ref), &payload).expect("publish on A");
        assert!(published.exceeds_control_frame_bound);
        let manifest = live_manifest(&content_ref, published.byte_len);
        let peers = vec![
            LiveMeshPeerBinding {
                peer_id: "peer-a".to_owned(),
                fault_domain: "zone-a".to_owned(),
                endpoint_addr: provider_a.endpoint_addr().clone(),
                store: std::sync::Arc::clone(provider_a.store()),
            },
            LiveMeshPeerBinding {
                peer_id: "peer-b".to_owned(),
                fault_domain: "zone-b".to_owned(),
                endpoint_addr: provider_b.endpoint_addr().clone(),
                store: std::sync::Arc::clone(provider_b.store()),
            },
        ];
        let adapter = LiveMeshTransferAdapter::open(LiveMeshTransferConfig {
            manifest: manifest.clone(),
            peers: peers.clone(),
            client_endpoint: client_endpoint.clone(),
            runtime: tokio::runtime::Handle::current(),
            max_blob_bytes: crate::blocks::DEFAULT_MAX_BLOB_BYTES,
            timeout: std::time::Duration::from_secs(LIVE_TIMEOUT_SECS),
        })
        .expect("live mesh adapter");
        let content_port = LiveMeshContentPort::new(peers);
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

    fn run_reconcile(&mut self, facts: &mut FactPorts, effects: &mut EffectPorts) -> ReconcileOutcome {
        let instance = active(self.manifest.clone(), facts);
        reconcile(instance, conformance_ports(facts, effects, &mut self.content_port, &mut self.adapter))
            .expect("live mesh reconcile")
    }

    async fn shutdown(self) {
        self.provider_a.shutdown().await.expect("shutdown A");
        self.provider_b.shutdown().await.expect("shutdown B");
        self.client_endpoint.close().await;
        std::fs::remove_dir_all(&self.dir_a).expect("remove dir A");
        std::fs::remove_dir_all(&self.dir_b).expect("remove dir B");
    }
}

fn live_facts_and_effects(manifest: &Manifest) -> (FactPorts, EffectPorts) {
    let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut facts = FactPorts::admitted(&events);
    let capacity = manifest.resources.max_transfer_bytes;
    for peer in &mut facts.membership.peers {
        peer.capacity_bytes = capacity;
    }
    let effects = EffectPorts::admitted(manifest, &events);
    (facts, effects)
}

// r[verify molten.content_replication.live_pooled_mesh_transfer]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_replication_repairs_large_blob_and_preserves_verified_commit_across_later_stream_drop() {
    let mut cluster = LiveClusterFixture::start("repair-and-post-commit-drop", 1).await;
    let (mut facts, mut effects) = live_facts_and_effects(&cluster.manifest);

    // Arm a stream drop AFTER caller already holds the Bao-verified durable commit receipt.
    cluster.adapter.arm_fault(LiveMeshFault::DropStreamAfterVerifiedCommitReceipt);
    let outcome = cluster.run_reconcile(&mut facts, &mut effects);
    assert_eq!(outcome.receipt.decision, ReceiptDecision::Complete);
    assert_eq!(outcome.status.verified_replicas, DEFAULT_REPLICAS);
    assert!(outcome.status.under_replicated.is_empty());
    assert_eq!(cluster.adapter.records().len(), 1);
    let record = &cluster.adapter.records()[0];
    assert_eq!(record.classification.delivery_outcome, molten_core::fabric_transport::DeliveryOutcome::Delivered);
    assert!(record.classification.is_durable_repair_verified);
    assert!(!record.classification.requires_durable_reconciliation);

    // Verify Node B durably persisted byte-identical >1 MiB content surviving a fresh handle reopen.
    let reopened_b = crate::node_state::DirectoryRoot::open_existing(&cluster.dir_b).expect("reopen B");
    let reopened_store_b = crate::blocks::PersistentBlobStore::from_root(
        reopened_b.chunk_store().expect("reopened chunk store B"),
        crate::blocks::DEFAULT_MAX_BLOB_BYTES as u64,
    )
    .expect("reopened store B");
    assert_eq!(
        reopened_store_b
            .get_verified(&cluster.content_ref, Some(cluster.payload.len() as u64))
            .expect("readback B"),
        cluster.payload
    );

    cluster.shutdown().await;
}

// r[verify molten.content_replication.live_pooled_mesh_transfer]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pre_effect_denial_is_not_delivered_while_transport_ack_only_and_lost_ack_are_uncertain_until_reconciled() {
    // 1. Pre-effect denial BEFORE submission -> NotDelivered (never Uncertain, zero wire attempts).
    let mut pre_cluster = LiveClusterFixture::start("pre-effect-denial", 2).await;
    let (mut pre_facts, mut pre_effects) = live_facts_and_effects(&pre_cluster.manifest);
    pre_cluster.adapter.arm_fault(LiveMeshFault::PreDialAdmissionDenied);
    let pre_outcome = pre_cluster.run_reconcile(&mut pre_facts, &mut pre_effects);
    assert_eq!(pre_outcome.receipt.decision, ReceiptDecision::Partial);
    assert_eq!(pre_outcome.status.under_replicated, vec![pre_cluster.content_ref.clone()]);
    assert_eq!(pre_effects.durable.history[0].outcome, OperationOutcome::Failed);
    assert_eq!(pre_cluster.adapter.wire_transfer_attempts(), 0);
    assert_eq!(
        pre_cluster.adapter.records()[0].classification.delivery_outcome,
        molten_core::fabric_transport::DeliveryOutcome::NotDelivered
    );
    assert!(!pre_cluster.adapter.records()[0].classification.requires_durable_reconciliation);
    assert!(!pre_cluster.provider_b.contains_verified_blob(&pre_cluster.content_ref).expect("B absent"));
    pre_cluster.shutdown().await;

    // 2. Bare transport ACK without durable commit receipt -> strictly Uncertain (NOT durable repair).
    let mut ack_cluster = LiveClusterFixture::start("transport-ack-only", 3).await;
    let (mut ack_facts, mut ack_effects) = live_facts_and_effects(&ack_cluster.manifest);
    ack_cluster.adapter.arm_fault(LiveMeshFault::TransportAckOnlyWithoutDurableCommit);
    let ack_outcome = ack_cluster.run_reconcile(&mut ack_facts, &mut ack_effects);
    assert_eq!(ack_outcome.receipt.decision, ReceiptDecision::Partial);
    assert_eq!(ack_outcome.status.under_replicated, vec![ack_cluster.content_ref.clone()]);
    assert_eq!(ack_effects.durable.history[0].outcome, OperationOutcome::Uncertain);
    let ack_class = &ack_cluster.adapter.records()[0].classification;
    assert_eq!(ack_class.delivery_outcome, molten_core::fabric_transport::DeliveryOutcome::Uncertain);
    assert!(!ack_class.is_durable_repair_verified);
    assert!(ack_class.requires_durable_reconciliation);
    assert_eq!(
        ack_class.compact_ack_verdict.and_then(|v| v.boundary),
        Some(molten_core::fabric_transport::AckBoundaryClaim::TransportWriteOnly)
    );
    ack_cluster.shutdown().await;

    // 3. Planted lost final ACK AFTER receiver durably committed -> strictly Uncertain, blocks blind
    //    retry, and clears only after reconciling receiver's verified durable inventory.
    let mut lost_cluster = LiveClusterFixture::start("lost-ack-reconcile", 4).await;
    let (mut lost_facts, mut lost_effects) = live_facts_and_effects(&lost_cluster.manifest);
    lost_cluster.adapter.arm_fault(LiveMeshFault::DropFinalAckAfterReceiverCommit);
    let lost_outcome = lost_cluster.run_reconcile(&mut lost_facts, &mut lost_effects);
    assert_eq!(lost_outcome.receipt.decision, ReceiptDecision::Partial);
    assert_eq!(lost_outcome.status.under_replicated, vec![lost_cluster.content_ref.clone()]);
    assert_eq!(lost_effects.durable.history[0].outcome, OperationOutcome::Uncertain);
    assert_eq!(lost_cluster.adapter.wire_transfer_attempts(), 1);
    assert!(
        lost_cluster
            .adapter
            .reconciliation()
            .is_blocked_pending_reconciliation("peer-b", &lost_cluster.content_ref)
    );
    // Receiver B actually persisted the Bao-verified blob durably before the final ACK was dropped!
    assert!(lost_cluster.provider_b.contains_verified_blob(&lost_cluster.content_ref).expect("B committed"));

    // Blind retry BEFORE reconciliation MUST NOT execute a second wire transfer!
    let pending_action = lost_outcome.plan.actions[0].clone();
    let blind_retry = lost_cluster.adapter.fetch(&pending_action).expect("blind retry held uncertain");
    assert!(matches!(blind_retry, TransferOutcome::Uncertain(_)));
    assert_eq!(lost_cluster.adapter.wire_transfer_attempts(), 1, "blind automatic retry must be blocked");

    // Reconcile against Node B's independently verified durable store -> clears hold as
    // AlreadyDurablyPresent.
    let content_ref = lost_cluster.content_ref.clone();
    let resolution = lost_cluster
        .adapter
        .reconcile_uncertain_receiver("peer-b", &content_ref)
        .expect("reconcile durable receiver state");
    assert!(
        matches!(
            resolution,
            DurableReconciliationOutcome::AlreadyDurablyPresent { verified_bytes, .. }
                if verified_bytes == lost_cluster.payload.len() as u64
        ),
        "expected AlreadyDurablyPresent, got {resolution:?}"
    );
    assert!(!lost_cluster.adapter.reconciliation().is_blocked_pending_reconciliation("peer-b", &content_ref));

    // Subsequent reconciliation observes Node B's verified durable inventory and clears the deficit
    // with ZERO redundant wire transfers!
    let reconciled_outcome = lost_cluster.run_reconcile(&mut lost_facts, &mut lost_effects);
    assert_eq!(reconciled_outcome.receipt.decision, ReceiptDecision::Complete);
    assert_eq!(reconciled_outcome.status.verified_replicas, DEFAULT_REPLICAS);
    assert!(reconciled_outcome.status.under_replicated.is_empty());
    assert_eq!(lost_cluster.adapter.wire_transfer_attempts(), 1, "zero redundant transfers after reconciliation");

    lost_cluster.shutdown().await;
}
