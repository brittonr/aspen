use base64::Engine;

fn seed_iroh_test_secret(service: &crate::SecretAuthorityService, secret_bytes: &[u8]) {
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
        crate::SecretWriteMode::Upsert,
        service.now_ms(),
    );
    assert_eq!(put.status, 200);
}

#[tokio::test]
async fn iroh_direct_lan_alpn_authenticates_peer_and_blocks_spoofing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_dir = dir.path().join("state");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x3b; 32]);
    let store = std::sync::Arc::new(crate::SecretStore::open_with_kek(&state_dir, kek).expect("store"));
    let service = crate::SecretAuthorityService::new(std::sync::Arc::clone(&store));

    let secret_bytes = b"IROH_LAN_SECRET_PAYLOAD";
    seed_iroh_test_secret(&service, secret_bytes);

    let server_key = ::iroh::SecretKey::from_bytes(&[0x10; 32]);
    let aspen3_key = ::iroh::SecretKey::from_bytes(&[0x30; 32]);
    let rogue_key = ::iroh::SecretKey::from_bytes(&[0x90; 32]);

    let mut peers = crate::AuthorityPeerMap::new();
    peers.insert(aspen3_key.public(), String::from("aspen3")).expect("insert peer");
    let bind_addr: std::net::SocketAddr = "127.0.0.1:0".parse().expect("loopback");
    let server =
        crate::AuthorityIrohServer::bind(Some(bind_addr), server_key, std::sync::Arc::new(peers), service.clone())
            .await
            .expect("bind iroh server");
    let target = server.endpoint_addr();

    let aspen3_client = crate::AuthorityIrohClient::bind(aspen3_key).await.expect("bind aspen3 client");
    let fetch_req = serde_json::json!({ "id": "shared/db/pass", "unit": "db.service" });
    let ok_resp = aspen3_client.fetch_secret_json(target.clone(), &fetch_req).await.expect("iroh fetch ok");
    assert_eq!(ok_resp["status"], 200);
    assert_eq!(super::decode_b64(&ok_resp, "plaintext_b64"), secret_bytes);

    let spoof_req = serde_json::json!({ "id": "shared/db/pass", "unit": "db.service", "machine": "aspen2" });
    let spoof_resp = aspen3_client.fetch_secret_json(target.clone(), &spoof_req).await.expect("iroh spoof resp");
    assert_eq!(
        (spoof_resp["status"].as_u64(), spoof_resp["error"]["code"].as_str()),
        (Some(403), Some("secret_machine_spoof"))
    );

    let rogue_client = crate::AuthorityIrohClient::bind(rogue_key).await.expect("bind rogue client");
    assert!(rogue_client.fetch_secret_json(target.clone(), &fetch_req).await.is_err());

    let revoke = service.handle_revoke_machine(
        br#"{"machine":"aspen3","reason":"iroh test revoke"}"#,
        Some("operator"),
        service.now_ms(),
    );
    assert_eq!(revoke.status, 200);

    let revoked_resp = aspen3_client.fetch_secret_json(target, &fetch_req).await.expect("iroh revoked resp");
    assert_eq!(
        (revoked_resp["status"].as_u64(), revoked_resp["error"]["code"].as_str()),
        (Some(403), Some("secret_machine_revoked"))
    );

    aspen3_client.close().await;
    rogue_client.close().await;
    server.shutdown().await;
}
