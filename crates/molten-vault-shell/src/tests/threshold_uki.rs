use base64::Engine;

use super::decode_b64;

#[tokio::test]
async fn http_vault_2_of_3_kek_shares_and_uki_attestation_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_dir = dir.path().join("state");
    let shares_dir = dir.path().join("kek-shares");
    let uki_policy_path = dir.path().join("uki-policy.json");

    // 1. Split a 32-byte Cluster KEK into 2-of-3 0600 JSON share files (aspen1 / aspen2 / mac-pro).
    let kek = molten_vault_core::ClusterKek::from_bytes([0x6d; 32]);
    let summary = crate::write_kek_shares_dir(&kek, 2, 3, &shares_dir).expect("write 2-of-3 shares");
    assert_eq!(summary.threshold_k, 2);
    assert_eq!(summary.total_n, 3);
    assert_eq!(summary.share_files.len(), 3);
    assert_eq!(summary.commitment_blake3.len(), 64);

    let share_1 = shares_dir.join("share-1.json");
    let share_2 = shares_dir.join("share-2.json");
    let share_3 = shares_dir.join("share-3.json");
    for share_path in [&share_1, &share_2, &share_3] {
        assert!(share_path.is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(share_path).expect("metadata").permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "share file must be 0600");
        }
    }

    // Single share (1-of-3) fails closed at startup.
    assert!(crate::VaultStore::open_with_kek_shares(&state_dir, std::slice::from_ref(&share_1)).is_err());

    // Tampered share fails closed at startup.
    let tampered_path = dir.path().join("tampered-share.json");
    let mut tampered_share = crate::load_kek_share_file(&share_2).expect("load share 2");
    tampered_share.payload[0] ^= 0x01;
    std::fs::write(&tampered_path, serde_json::to_vec(&tampered_share).expect("json")).expect("write tampered");
    assert!(crate::VaultStore::open_with_kek_shares(&state_dir, &[share_1.clone(), tampered_path]).is_err());

    // 2. Write and load an ApprovedUkiPolicy JSON file enforcing measured UKI for aspen2.
    let approved_uki = "1111111111111111111111111111111111111111111111111111111111111111";
    let unapproved_uki = "2222222222222222222222222222222222222222222222222222222222222222";
    std::fs::write(
        &uki_policy_path,
        serde_json::to_vec_pretty(&serde_json::json!({
            "require_uki_attestation": true,
            "machines": {
                "aspen2": [approved_uki]
            }
        }))
        .expect("uki policy json"),
    )
    .expect("write uki policy");
    let uki_policy = crate::load_uki_policy_file(&uki_policy_path).expect("load uki policy");

    // 3. Boot HTTP vault unsealed from shares (1, 3) with --uki-policy attached.
    let store = std::sync::Arc::new(
        crate::VaultStore::open_with_kek_shares(&state_dir, &[share_1.clone(), share_3.clone()])
            .expect("open store with shares 1+3"),
    );
    let service = crate::VaultAuthorityService::new(std::sync::Arc::clone(&store)).with_uki_policy(uki_policy.clone());
    let addr: std::net::SocketAddr = "127.0.0.1:0".parse().expect("loopback");
    let server = crate::VaultHttpServer::bind(addr, service).await.expect("bind http");
    let client = crate::VaultHttpClient::new(&format!("http://{}", server.local_addr())).expect("client");

    let secret_payload = b"THRESHOLD_UKI_PROTECTED_SECRET_V1";
    let put = client
        .post_json(
            "/v1/secrets/put",
            &serde_json::json!({
                "id": "shared/vault/threshold-test",
                "plaintext_b64": base64::engine::general_purpose::STANDARD.encode(secret_payload),
                "acl": {
                    "allowed_machines": ["aspen2"],
                    "allowed_units": ["aspen-agent.service"],
                    "max_lease_secs": 600,
                    "allow_offline_cache": false
                }
            }),
        )
        .await
        .expect("put");
    assert_eq!(put.status, 200);

    // 4a. Approved UKI via HTTP header `X-Aspen-Measured-Uki` -> 200 OK + exact plaintext.
    let body_without_uki = serde_json::to_vec(&crate::VaultFetchRequest {
        id: String::from("shared/vault/threshold-test"),
        unit: String::from("aspen-agent.service"),
        machine: Some(String::from("aspen2")),
        capability_token: None,
        measured_uki_blake3: None,
    })
    .expect("encode request");
    let ok_header = client
        .request_json_with_headers(hyper::Method::POST, "/v1/secrets/fetch", Some(body_without_uki.clone()), &[(
            "X-Aspen-Measured-Uki",
            approved_uki,
        )])
        .await
        .expect("fetch with header uki");
    assert_eq!(ok_header.status, 200);
    assert_eq!(decode_b64(&ok_header.body, "plaintext_b64"), secret_payload);

    // 4b. Approved UKI via `measured_uki_blake3` body field -> 200 OK + exact plaintext.
    let ok_body = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::to_value(&crate::VaultFetchRequest {
                id: String::from("shared/vault/threshold-test"),
                unit: String::from("aspen-agent.service"),
                machine: Some(String::from("aspen2")),
                capability_token: None,
                measured_uki_blake3: Some(String::from(approved_uki)),
            })
            .expect("value"),
        )
        .await
        .expect("fetch with body uki");
    assert_eq!(ok_body.status, 200);
    assert_eq!(decode_b64(&ok_body.body, "plaintext_b64"), secret_payload);

    // 4c. Missing UKI -> 403 Forbidden (zero plaintext leaked).
    let missing_uki = client
        .request_json(hyper::Method::POST, "/v1/secrets/fetch", Some(body_without_uki.clone()))
        .await
        .expect("fetch missing uki");
    assert_eq!(missing_uki.status, 403);
    assert_eq!(missing_uki.body["error"]["code"], "secret_uki_attestation_denied");
    assert!(missing_uki.body.get("plaintext_b64").is_none());

    // 4d. Wrong (unapproved) UKI -> 403 Forbidden.
    let wrong_uki = client
        .request_json_with_headers(hyper::Method::POST, "/v1/secrets/fetch", Some(body_without_uki.clone()), &[(
            "X-Aspen-Measured-Uki",
            unapproved_uki,
        )])
        .await
        .expect("fetch wrong uki");
    assert_eq!(wrong_uki.status, 403);
    assert_eq!(wrong_uki.body["error"]["code"], "secret_uki_attestation_denied");
    assert!(wrong_uki.body.get("plaintext_b64").is_none());

    // 4e. Malformed UKI -> 403 Forbidden.
    let malformed_uki = client
        .request_json_with_headers(hyper::Method::POST, "/v1/secrets/fetch", Some(body_without_uki), &[(
            "X-Aspen-Measured-Uki",
            "bad-hex",
        )])
        .await
        .expect("fetch malformed uki");
    assert_eq!(malformed_uki.status, 403);
    assert_eq!(malformed_uki.body["error"]["code"], "secret_uki_attestation_denied");

    // 4f. Conflicting header vs body UKI -> 403 Forbidden.
    let conflict_body = serde_json::to_vec(&crate::VaultFetchRequest {
        id: String::from("shared/vault/threshold-test"),
        unit: String::from("aspen-agent.service"),
        machine: Some(String::from("aspen2")),
        capability_token: None,
        measured_uki_blake3: Some(String::from(unapproved_uki)),
    })
    .expect("encode conflict");
    let conflict_uki = client
        .request_json_with_headers(hyper::Method::POST, "/v1/secrets/fetch", Some(conflict_body), &[(
            "X-Aspen-Measured-Uki",
            approved_uki,
        )])
        .await
        .expect("fetch conflict uki");
    assert_eq!(conflict_uki.status, 403);
    assert_eq!(conflict_uki.body["error"]["code"], "secret_uki_attestation_denied");

    // 5. Verify audit trail records explicit `uki_attestation_denied` events.
    let audit = client.get_json("/v1/secrets/audit?limit=100").await.expect("audit");
    assert_eq!(audit.status, 200);
    let events = audit.body["events"].as_array().expect("events array");
    let has_uki_denial = |reason: &str| {
        events.iter().any(|ev| {
            ev["action"] == "uki_attestation_denied"
                && ev["outcome"]["status"] == "denied"
                && ev["outcome"]["reason"] == reason
        })
    };
    assert!(has_uki_denial("uki_measurement_missing"));
    assert!(has_uki_denial("uki_hash_not_approved"));
    assert!(has_uki_denial("uki_measurement_malformed"));
    assert!(has_uki_denial("uki_measurement_conflict"));

    server.shutdown().await;

    // 6. Restart vault with a DIFFERENT 2-of-3 quorum (shares 2 + 3) and prove exact decryption!
    let store2 = std::sync::Arc::new(
        crate::VaultStore::open_with_kek_shares(&state_dir, &[share_2, share_3]).expect("open store with shares 2+3"),
    );
    let service2 = crate::VaultAuthorityService::new(store2).with_uki_policy(uki_policy);
    let server2 = crate::VaultHttpServer::bind(addr, service2).await.expect("bind http 2");
    let client2 = crate::VaultHttpClient::new(&format!("http://{}", server2.local_addr())).expect("client 2");

    let fetch_after_quorum_restart = client2
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/vault/threshold-test",
                "unit": "aspen-agent.service",
                "machine": "aspen2",
                "measured_uki_blake3": approved_uki
            }),
        )
        .await
        .expect("fetch after shares 2+3 restart");
    assert_eq!(fetch_after_quorum_restart.status, 200);
    assert_eq!(decode_b64(&fetch_after_quorum_restart.body, "plaintext_b64"), secret_payload);

    server2.shutdown().await;
}
