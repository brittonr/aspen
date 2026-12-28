use base64::Engine;

use super::decode_b64;

#[tokio::test]
async fn iroh_direct_lan_alpn_authenticates_peer_and_blocks_spoofing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_dir = dir.path().join("state");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x3b; 32]);
    let store = std::sync::Arc::new(crate::VaultStore::open_with_kek(&state_dir, kek).expect("store"));
    let service = crate::VaultAuthorityService::new(std::sync::Arc::clone(&store));

    let secret_bytes = b"IROH_LAN_SECRET_PAYLOAD";
    let put = service.handle_put(
        &serde_json::to_vec(&serde_json::json!({
            "id": "shared/db/pass",
            "plaintext_b64": base64::engine::general_purpose::STANDARD.encode(secret_bytes),
            "acl": {
                "allowed_machines": ["aspen2", "aspen3"],
                "allowed_units": ["db.service"],
                "max_lease_secs": 600,
                "allow_offline_cache": false
            }
        }))
        .expect("json"),
        Some("operator"),
        false,
        crate::now_unix_ms(),
    );
    assert_eq!(put.status, 200);

    let server_key = ::iroh::SecretKey::from_bytes(&[0x10; 32]);
    let aspen3_key = ::iroh::SecretKey::from_bytes(&[0x30; 32]);
    let rogue_key = ::iroh::SecretKey::from_bytes(&[0x90; 32]);

    let mut peers = crate::VaultPeerMap::new();
    peers.insert(aspen3_key.public(), String::from("aspen3")).expect("insert peer");
    let bind_addr: std::net::SocketAddr = "127.0.0.1:0".parse().expect("loopback");
    let server = crate::VaultIrohServer::bind(Some(bind_addr), server_key, std::sync::Arc::new(peers), service.clone())
        .await
        .expect("bind iroh server");
    let target = server.endpoint_addr();

    let aspen3_client = crate::VaultIrohClient::bind(aspen3_key).await.expect("bind aspen3 client");

    // 1. Authorized peer aspen3 fetches over /onix/secrets/1 -> succeeds.
    let ok_resp = aspen3_client
        .fetch_secret_json(
            target.clone(),
            &serde_json::json!({
                "id": "shared/db/pass",
                "unit": "db.service"
            }),
        )
        .await
        .expect("iroh fetch ok");
    assert_eq!(ok_resp["status"], 200);
    assert_eq!(decode_b64(&ok_resp, "plaintext_b64"), secret_bytes);

    // 2. aspen3 tries to spoof machine="aspen2" -> 403 secret_machine_spoof!
    let spoof_resp = aspen3_client
        .fetch_secret_json(
            target.clone(),
            &serde_json::json!({
                "id": "shared/db/pass",
                "unit": "db.service",
                "machine": "aspen2"
            }),
        )
        .await
        .expect("iroh spoof resp");
    assert_eq!(spoof_resp["status"], 403);
    assert_eq!(spoof_resp["error"]["code"], "secret_machine_spoof");

    // 3. Unknown peer EndpointId -> connection rejected!
    let rogue_client = crate::VaultIrohClient::bind(rogue_key).await.expect("bind rogue client");
    let rogue_res = rogue_client
        .fetch_secret_json(
            target.clone(),
            &serde_json::json!({
                "id": "shared/db/pass",
                "unit": "db.service"
            }),
        )
        .await;
    assert!(rogue_res.is_err());

    // 4. Revoke aspen3 -> subsequent /onix/secrets/1 fetch immediately denied.
    let revoke = service.handle_revoke_machine(
        br#"{"machine":"aspen3","reason":"iroh test revoke"}"#,
        Some("operator"),
        crate::now_unix_ms(),
    );
    assert_eq!(revoke.status, 200);

    let revoked_resp = aspen3_client
        .fetch_secret_json(
            target,
            &serde_json::json!({
                "id": "shared/db/pass",
                "unit": "db.service"
            }),
        )
        .await
        .expect("iroh revoked resp");
    assert_eq!(revoked_resp["status"], 403);
    assert_eq!(revoked_resp["error"]["code"], "secret_machine_revoked");

    aspen3_client.close().await;
    rogue_client.close().await;
    server.shutdown().await;
}
