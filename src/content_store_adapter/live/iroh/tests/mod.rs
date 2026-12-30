//! Positive and planted-negative verification for handle-rooted durable `/iroh-bytes/4`
//! streaming, outer root-path replacement survival, Bao tamper rejection, Basalt/UCAN
//! pre-chunk authorization, and direct-only bulk path affinity.

use basalt::ucan::TokenSigner;

use super::*;

const ONE_POINT_TWO_FIVE_MIB: usize = 1_280 * 1_024;
const VERIFICATION_TIME_SECS: u64 = 150;
const TEST_TIMEOUT_SECS: u64 = 15;

fn unique_temp_dir(label: &str) -> std::path::PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nonce = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("molten-durable-iroh-{label}-{}-{nonce}", std::process::id()));
    if path.exists() {
        std::fs::remove_dir_all(&path).expect("remove stale durable iroh test dir");
    }
    std::fs::create_dir_all(&path).expect("create durable iroh test dir");
    path
}

fn deterministic_snapshot_payload(len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    for idx in 0..len {
        out.push(((idx.wrapping_mul(31).wrapping_add(idx >> 8)) & 0xFF) as u8);
    }
    out
}

fn build_basalt_gate(
    authorized_endpoint: iroh::EndpointId,
    blob_ref: &str,
    not_before: u64,
    expires_at: u64,
) -> BasaltBlobGate {
    let issuer_seed = [21u8; 32];
    let holder_seed = [23u8; 32];
    let issuer = basalt::ucan::Ed25519InMemorySigner::from_seed_bytes(issuer_seed);
    let holder = basalt::ucan::Ed25519InMemorySigner::from_seed_bytes(holder_seed);
    let issuer_did = issuer.issuer().expect("issuer DID").as_str().to_owned();
    let issuer_key = ed25519_dalek::SigningKey::from_bytes(&issuer_seed).verifying_key().to_bytes();
    let holder_did = holder.issuer().expect("holder DID").as_str().to_owned();
    let holder_key = ed25519_dalek::SigningKey::from_bytes(&holder_seed).verifying_key().to_bytes();
    let audience = basalt::ucan::AudienceDid::from(holder.issuer().expect("holder audience"));
    let capabilities = basalt::ucan::CapabilitySet::new(vec![
        basalt::ucan::CapabilityDocument::new(
            format!("{BLOB_PROVIDER_RESOURCE_PREFIX}{blob_ref}"),
            BLOB_PROVIDER_ABILITY.to_owned(),
        )
        .expect("blob capability"),
    ])
    .expect("capability set");
    let token = basalt::ucan::issue_token_with_signer(
        &issuer,
        &audience,
        &capabilities,
        &basalt::ucan::ProofReferences::empty(),
        basalt::ucan::TokenTimeBounds::new(not_before, expires_at).expect("token bounds"),
    )
    .expect("signed UCAN token");
    BasaltBlobGate::new(BasaltBlobPolicyInput {
        policy_json: default_blob_policy_json().to_owned(),
        trusted_issuer_did: issuer_did,
        trusted_issuer_key: issuer_key,
        verification_time_secs: VERIFICATION_TIME_SECS,
        grants: vec![PeerBlobGrant {
            endpoint_id: authorized_endpoint,
            holder_did,
            holder_key,
            compact_token: token.as_str().to_owned(),
            proof_tokens: Vec::new(),
        }],
        revoked_proof_refs: Vec::new(),
        allowed_blob_refs: None,
    })
    .expect("Basalt blob gate")
}

async fn bind_client(seed: [u8; 32]) -> iroh::Endpoint {
    iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .secret_key(iroh::SecretKey::from_bytes(&seed))
        .relay_mode(iroh::RelayMode::Disabled)
        .bind()
        .await
        .expect("bind test client endpoint")
}

// r[verify molten.content_store.durable_iroh_blobs_streaming]
#[tokio::test]
async fn multi_megabyte_snapshot_streams_survives_root_replacement_and_persists_across_restart() {
    let payload = deterministic_snapshot_payload(ONE_POINT_TWO_FIVE_MIB);
    let expected_ref = crate::codec::content_ref_from_bytes(&payload);
    let root_a_path = unique_temp_dir("node-a");
    let root_a_moved = unique_temp_dir("node-a-moved");
    std::fs::remove_dir_all(&root_a_moved).expect("clear move target");
    let root_b_path = unique_temp_dir("node-b");

    let client_b = bind_client([32; 32]).await;
    let access_gate = ProviderAccessGate::basalt_ucan(build_basalt_gate(client_b.id(), &expected_ref, 100, 200));

    // Anchor node A strictly through NodeStateRoot open-directory capability handle.
    let node_state_a = crate::node_state::DirectoryRoot::open(&root_a_path).expect("open node A state root");
    let provider_a = DurableBlobNode::start_from_node_state(&node_state_a, DurableBlobNodeConfig {
        max_blob_bytes: crate::blocks::DEFAULT_MAX_BLOB_BYTES,
        secret_key: iroh::SecretKey::from_bytes(&[31; 32]),
        access_gate,
        path_policy: BulkStreamPathPolicy::DirectOnly,
    })
    .await
    .expect("start durable provider A");

    let published = provider_a.publish_blob(Some(&expected_ref), &payload).expect("publish >1 MiB snapshot");
    assert!(published.exceeds_control_frame_bound, "payload >64 KiB must travel as BLAKE3 ref + bulk stream");
    assert_eq!(published.byte_len, payload.len() as u64);

    // Root-path replacement control: move Node A's outer directory away and put a decoy empty
    // directory at the original path while the open capability handle remains bound.
    std::fs::rename(&root_a_path, &root_a_moved).expect("move Node A outer root path");
    std::fs::create_dir_all(&root_a_path).expect("place empty decoy at original Node A path");

    // Node B fetches over /iroh-bytes/4 into its own handle-rooted durable store.
    let node_state_b = crate::node_state::DirectoryRoot::open(&root_b_path).expect("open node B state root");
    let store_b = crate::blocks::PersistentBlobStore::from_root(
        node_state_b.chunk_store().expect("node B chunk store"),
        crate::blocks::DEFAULT_MAX_BLOB_BYTES as u64,
    )
    .expect("persistent store B");

    let receipt = fetch_and_commit_durable_blob(DurableBlobFetchInput {
        client: &client_b,
        provider_addr: provider_a.endpoint_addr().clone(),
        expected_blob_ref: &published.blob_ref,
        expected_len: Some(published.byte_len),
        destination_store: &store_b,
        max_blob_bytes: crate::blocks::DEFAULT_MAX_BLOB_BYTES,
        timeout: std::time::Duration::from_secs(TEST_TIMEOUT_SECS),
    })
    .await
    .expect("fetch >1 MiB snapshot after root replacement");
    assert_eq!(receipt.blob_ref, expected_ref);
    assert_eq!(receipt.byte_len, payload.len() as u64);
    assert_eq!(provider_a.metrics().served_requests(), 1);
    assert_eq!(provider_a.metrics().permission_denials(), 0);

    // Tear down both provider A and store B completely to verify durable persistence across restart.
    provider_a.shutdown().await.expect("shutdown provider A");
    client_b.close().await;
    drop(store_b);
    drop(node_state_b);

    let restarted_state_b =
        crate::node_state::DirectoryRoot::open_existing(&root_b_path).expect("reopen node B state root");
    let restarted_store_b = crate::blocks::PersistentBlobStore::from_root(
        restarted_state_b.chunk_store().expect("restarted node B chunk store"),
        crate::blocks::DEFAULT_MAX_BLOB_BYTES as u64,
    )
    .expect("restarted persistent store B");
    assert!(restarted_store_b.contains_verified(&expected_ref).expect("contains verified after restart"));
    let readback = restarted_store_b
        .get_verified(&expected_ref, Some(published.byte_len))
        .expect("read back >1 MiB snapshot after restart");
    assert_eq!(readback, payload);

    std::fs::remove_dir_all(&root_a_path).expect("remove decoy A");
    std::fs::remove_dir_all(&root_a_moved).expect("remove moved A");
    std::fs::remove_dir_all(&root_b_path).expect("remove B");
}

// r[verify molten.content_store.durable_iroh_blobs_streaming]
#[tokio::test]
async fn tampered_chunk_stream_unauthorized_fetch_and_direct_path_loss_fail_closed() {
    let payload = deterministic_snapshot_payload(ONE_POINT_TWO_FIVE_MIB);
    let expected_ref = crate::codec::content_ref_from_bytes(&payload);
    let root_a_path = unique_temp_dir("neg-a");
    let root_b_path = unique_temp_dir("neg-b");

    let authorized_client = bind_client([42; 32]).await;
    let unauthorized_client = bind_client([43; 32]).await;

    let gate = build_basalt_gate(authorized_client.id(), &expected_ref, 100, 200);
    let auth_lock = std::sync::Arc::new(std::sync::RwLock::new(gate));
    let access_gate = ProviderAccessGate::BasaltUcan(std::sync::Arc::clone(&auth_lock));

    let node_state_a = crate::node_state::DirectoryRoot::open(&root_a_path).expect("open neg A");
    let provider_a = DurableBlobNode::start_from_node_state(&node_state_a, DurableBlobNodeConfig {
        max_blob_bytes: crate::blocks::DEFAULT_MAX_BLOB_BYTES,
        secret_key: iroh::SecretKey::from_bytes(&[41; 32]),
        access_gate,
        path_policy: BulkStreamPathPolicy::DirectOnly,
    })
    .await
    .expect("start neg provider A");
    let published = provider_a.publish_blob(Some(&expected_ref), &payload).expect("publish >1 MiB neg blob");

    let node_state_b = crate::node_state::DirectoryRoot::open(&root_b_path).expect("open neg B");
    let store_b = crate::blocks::PersistentBlobStore::from_root(
        node_state_b.chunk_store().expect("neg B chunk store"),
        crate::blocks::DEFAULT_MAX_BLOB_BYTES as u64,
    )
    .expect("neg store B");

    // 1. Unauthorized peer MUST abort with PermissionDenied BEFORE any chunk byte is written.
    let unauth_err = fetch_and_commit_durable_blob(DurableBlobFetchInput {
        client: &unauthorized_client,
        provider_addr: provider_a.endpoint_addr().clone(),
        expected_blob_ref: &published.blob_ref,
        expected_len: Some(published.byte_len),
        destination_store: &store_b,
        max_blob_bytes: crate::blocks::DEFAULT_MAX_BLOB_BYTES,
        timeout: std::time::Duration::from_secs(TEST_TIMEOUT_SECS),
    })
    .await
    .expect_err("unauthorized peer must be denied");
    assert_eq!(unauth_err, BlobTransferError::PermissionDenied);
    assert_eq!(provider_a.metrics().permission_denials(), 1);
    assert_eq!(provider_a.metrics().bytes_written_on_wire(), 0);
    assert!(!store_b.contains_verified(&expected_ref).expect("no commit on denial"));

    // 2. Direct-path loss on DirectOnly bulk affinity MUST fail closed with zero wire bytes.
    provider_a.set_fault(ProviderFault::SimulateDirectPathLost);
    let direct_err = fetch_and_commit_durable_blob(DurableBlobFetchInput {
        client: &authorized_client,
        provider_addr: provider_a.endpoint_addr().clone(),
        expected_blob_ref: &published.blob_ref,
        expected_len: Some(published.byte_len),
        destination_store: &store_b,
        max_blob_bytes: crate::blocks::DEFAULT_MAX_BLOB_BYTES,
        timeout: std::time::Duration::from_secs(TEST_TIMEOUT_SECS),
    })
    .await
    .expect_err("direct-path loss must refuse bulk stream");
    assert_eq!(direct_err, BlobTransferError::DirectPathRequired);
    assert_eq!(provider_a.metrics().path_policy_denials(), 1);
    assert_eq!(provider_a.metrics().bytes_written_on_wire(), 0);
    assert!(!store_b.contains_verified(&expected_ref).expect("no commit on direct-path loss"));

    // 3. Planted tampered Bao chunk stream MUST fail with IntegrityViolation without durable commit.
    provider_a.set_fault(ProviderFault::CorruptEncodedByteAt(256));
    let corrupt_err = fetch_and_commit_durable_blob(DurableBlobFetchInput {
        client: &authorized_client,
        provider_addr: provider_a.endpoint_addr().clone(),
        expected_blob_ref: &published.blob_ref,
        expected_len: Some(published.byte_len),
        destination_store: &store_b,
        max_blob_bytes: crate::blocks::DEFAULT_MAX_BLOB_BYTES,
        timeout: std::time::Duration::from_secs(TEST_TIMEOUT_SECS),
    })
    .await
    .expect_err("tampered Bao stream must fail closed");
    assert!(
        matches!(corrupt_err, BlobTransferError::IntegrityViolation(_)),
        "expected IntegrityViolation, got {corrupt_err:?}"
    );
    assert!(!store_b.contains_verified(&expected_ref).expect("no durable commit on Bao tamper"));

    // 4. Dynamic peer revocation denies subsequent fetches with PermissionDenied and zero new bytes.
    provider_a.set_fault(ProviderFault::None);
    let bytes_before_revoke = provider_a.metrics().bytes_written_on_wire();
    assert!(auth_lock.write().expect("auth write lock").revoke_peer(&authorized_client.id()));
    let revoked_err = fetch_and_commit_durable_blob(DurableBlobFetchInput {
        client: &authorized_client,
        provider_addr: provider_a.endpoint_addr().clone(),
        expected_blob_ref: &published.blob_ref,
        expected_len: Some(published.byte_len),
        destination_store: &store_b,
        max_blob_bytes: crate::blocks::DEFAULT_MAX_BLOB_BYTES,
        timeout: std::time::Duration::from_secs(TEST_TIMEOUT_SECS),
    })
    .await
    .expect_err("revoked peer must be denied");
    assert_eq!(revoked_err, BlobTransferError::PermissionDenied);
    assert_eq!(provider_a.metrics().permission_denials(), 2);
    assert_eq!(provider_a.metrics().bytes_written_on_wire(), bytes_before_revoke);

    provider_a.shutdown().await.expect("shutdown neg provider A");
    authorized_client.close().await;
    unauthorized_client.close().await;
    std::fs::remove_dir_all(&root_a_path).expect("remove neg A");
    std::fs::remove_dir_all(&root_b_path).expect("remove neg B");
}
