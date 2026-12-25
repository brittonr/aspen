use base64::Engine;

fn decode_b64(value: &serde_json::Value, field: &str) -> Vec<u8> {
    let encoded = value.get(field).and_then(serde_json::Value::as_str).expect("base64 field present");
    base64::engine::general_purpose::STANDARD.decode(encoded.as_bytes()).expect("valid base64")
}

fn scan_dir_for_substring(dir: &std::path::Path, needle: &[u8]) -> bool {
    let entries = std::fs::read_dir(dir).expect("read state dir");
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            if scan_dir_for_substring(&path, needle) {
                return true;
            }
        } else if path.is_file() {
            let data = std::fs::read(&path).expect("read state file");
            if data.windows(needle.len()).any(|window| window == needle) {
                return true;
            }
        }
    }
    false
}

async fn spawn_http_vault(
    state_dir: &std::path::Path,
    kek_file: &std::path::Path,
) -> (crate::VaultHttpServer, crate::VaultHttpClient, std::sync::Arc<crate::VaultStore>) {
    let store = std::sync::Arc::new(crate::VaultStore::open(state_dir, kek_file).expect("open store"));
    let service = crate::VaultAuthorityService::new(std::sync::Arc::clone(&store));
    let addr: std::net::SocketAddr = "127.0.0.1:0".parse().expect("loopback addr");
    let server = crate::VaultHttpServer::bind(addr, service).await.expect("bind http");
    let url = format!("http://{}", server.local_addr());
    let client = crate::VaultHttpClient::new(&url).expect("client");
    (server, client, store)
}

#[tokio::test]
async fn http_vault_lifecycle_restart_zero_plaintext_and_audit() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_dir = dir.path().join("state");
    let kek_file = dir.path().join("cluster.kek");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x5c; 32]);
    std::fs::write(&kek_file, format!("{}\n", kek.to_hex())).expect("write kek");

    let secret_v1 = b"ASPEN_ULTRA_SECRET_PG_PASS_V1_998877";
    let secret_v2 = b"ASPEN_ULTRA_SECRET_PG_PASS_V2_665544";

    let (server, client, _store) = spawn_http_vault(&state_dir, &kek_file).await;

    // Health check.
    let health = client.get_json("/v1/secrets/health").await.expect("health");
    assert_eq!(health.status, 200);
    assert_eq!(health.body["status"], "ok");

    // 1. Live HTTP put -> authorized fetch ({id, unit, machine}) returns exact plaintext + v1 +
    //    commitment.
    let put_reply = client
        .post_json(
            "/v1/secrets/put",
            &serde_json::json!({
                "id": "shared/postgres/password",
                "plaintext_b64": base64::engine::general_purpose::STANDARD.encode(secret_v1),
                "acl": {
                    "allowed_machines": ["aspen2", "aspen3"],
                    "allowed_units": ["postgres.service"],
                    "max_lease_secs": 900,
                    "allow_offline_cache": false
                }
            }),
        )
        .await
        .expect("put");
    assert_eq!(put_reply.status, 200);
    assert_eq!(put_reply.body["version"], 1);
    let commit_v1 = put_reply.body["commitment"].as_str().expect("commitment").to_owned();
    assert!(commit_v1.starts_with("blake3:"));

    let fetch_v1 = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/postgres/password",
                "unit": "postgres.service",
                "machine": "aspen2"
            }),
        )
        .await
        .expect("fetch v1");
    assert_eq!(fetch_v1.status, 200);
    assert_eq!(fetch_v1.body["version"], 1);
    assert_eq!(fetch_v1.body["commitment"], commit_v1);
    assert_eq!(decode_b64(&fetch_v1.body, "plaintext_b64"), secret_v1);
    assert_eq!(fetch_v1.body["reveal_receipt"]["decision"], "pass");

    // 2. Wrong unit or wrong machine -> 403 Forbidden (zero plaintext leaked).
    let bad_unit = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/postgres/password",
                "unit": "nginx.service",
                "machine": "aspen2"
            }),
        )
        .await
        .expect("bad unit");
    assert_eq!(bad_unit.status, 403);
    assert!(bad_unit.body.get("plaintext_b64").is_none());

    let bad_machine = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/postgres/password",
                "unit": "postgres.service",
                "machine": "rogue"
            }),
        )
        .await
        .expect("bad machine");
    assert_eq!(bad_machine.status, 403);
    assert!(bad_machine.body.get("plaintext_b64").is_none());

    // 3. Live rotate -> v1 -> v2 immediately served without restart.
    let rot_reply = client
        .post_json(
            "/v1/secrets/rotate",
            &serde_json::json!({
                "id": "shared/postgres/password",
                "plaintext_b64": base64::engine::general_purpose::STANDARD.encode(secret_v2)
            }),
        )
        .await
        .expect("rotate");
    assert_eq!(rot_reply.status, 200);
    assert_eq!(rot_reply.body["version"], 2);

    let fetch_v2 = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/postgres/password",
                "unit": "postgres.service",
                "machine": "aspen3"
            }),
        )
        .await
        .expect("fetch v2");
    assert_eq!(fetch_v2.status, 200);
    assert_eq!(fetch_v2.body["version"], 2);
    assert_eq!(decode_b64(&fetch_v2.body, "plaintext_b64"), secret_v2);

    // 4. Instant revoke-machine -> 403; restore-machine -> access restored.
    let revoke = client
        .post_json("/v1/secrets/revoke-machine", &serde_json::json!({ "machine": "aspen2", "reason": "compromised" }))
        .await
        .expect("revoke");
    assert_eq!(revoke.status, 200);

    let revoked_fetch = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/postgres/password",
                "unit": "postgres.service",
                "machine": "aspen2"
            }),
        )
        .await
        .expect("revoked fetch");
    assert_eq!(revoked_fetch.status, 403);
    assert!(revoked_fetch.body.get("plaintext_b64").is_none());

    let restore = client
        .post_json("/v1/secrets/restore-machine", &serde_json::json!({ "machine": "aspen2" }))
        .await
        .expect("restore");
    assert_eq!(restore.status, 200);
    assert_eq!(restore.body["was_revoked"], true);

    let restored_fetch = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/postgres/password",
                "unit": "postgres.service",
                "machine": "aspen2"
            }),
        )
        .await
        .expect("restored fetch");
    assert_eq!(restored_fetch.status, 200);
    assert_eq!(decode_b64(&restored_fetch.body, "plaintext_b64"), secret_v2);

    // List metadata never leaks plaintext.
    let list_reply = client.get_json("/v1/secrets/list").await.expect("list");
    assert_eq!(list_reply.status, 200);
    let list_str = list_reply.body.to_string();
    assert!(!list_str.contains("ASPEN_ULTRA_SECRET"));

    // 5. Restart from --state-dir reloads encrypted catalog; ZERO plaintext bytes on disk!
    server.shutdown().await;
    assert!(!scan_dir_for_substring(&state_dir, secret_v1));
    assert!(!scan_dir_for_substring(&state_dir, secret_v2));
    assert!(!scan_dir_for_substring(&state_dir, kek.as_bytes()));

    let (server2, client2, _store2) = spawn_http_vault(&state_dir, &kek_file).await;
    let reloaded_fetch = client2
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/postgres/password",
                "unit": "postgres.service",
                "machine": "aspen2"
            }),
        )
        .await
        .expect("reloaded fetch");
    assert_eq!(reloaded_fetch.status, 200);
    assert_eq!(reloaded_fetch.body["version"], 2);
    assert_eq!(decode_b64(&reloaded_fetch.body, "plaintext_b64"), secret_v2);

    // 6. Audit returns all events (put, fetch, deny, rotate, revoke_machine, restore_machine).
    let audit = client2.get_json("/v1/secrets/audit?limit=100").await.expect("audit");
    assert_eq!(audit.status, 200);
    let events = audit.body["events"].as_array().expect("events array");
    let has_action =
        |act: &str, status: &str| events.iter().any(|ev| ev["action"] == act && ev["outcome"]["status"] == status);
    assert!(has_action("put", "allowed"));
    assert!(has_action("rotate", "allowed"));
    assert!(has_action("fetch", "allowed"));
    assert!(has_action("fetch", "denied"));
    assert!(has_action("revoke_machine", "allowed"));
    assert!(has_action("restore_machine", "allowed"));

    server2.shutdown().await;
}

#[tokio::test]
async fn http_capability_token_and_deny_unknown_fields() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_dir = dir.path().join("state");
    let kek_file = dir.path().join("cluster.kek");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x7a; 32]);
    std::fs::write(&kek_file, kek.to_hex()).expect("write kek");

    let (server, client, store) = spawn_http_vault(&state_dir, &kek_file).await;
    let put = client
        .post_json(
            "/v1/secrets/put",
            &serde_json::json!({
                "id": "shared/redis/auth",
                "plaintext_b64": base64::engine::general_purpose::STANDARD.encode(b"redis-pass"),
                "acl": {
                    "allowed_machines": ["aspen1"],
                    "allowed_units": ["redis.service"],
                    "max_lease_secs": 300,
                    "allow_offline_cache": false
                }
            }),
        )
        .await
        .expect("put");
    assert_eq!(put.status, 200);

    let secret_id = molten_vault_core::SecretId::parse("shared/redis/auth").expect("id");
    let token =
        molten_vault_core::issue_capability_token(store.capability_key(), &molten_vault_core::CapabilityClaims {
            token_id: String::from("cap-live-1"),
            machine: String::from("aspen1"),
            unit: String::from("redis.service"),
            secret_id,
            expires_ms: crate::now_unix_ms().saturating_add(60_000),
        })
        .expect("issue cap");

    let ok_cap = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/redis/auth",
                "unit": "redis.service",
                "machine": "aspen1",
                "capability_token": token
            }),
        )
        .await
        .expect("cap fetch");
    assert_eq!(ok_cap.status, 200);
    assert!(ok_cap.body["reveal_receipt"]["capability_claim_ref"].is_string());

    let bad_cap = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/redis/auth",
                "unit": "redis.service",
                "machine": "aspen1",
                "capability_token": "aspen.cap.v1.deadbeef.0000000000000000000000000000000000000000000000000000000000000000"
            }),
        )
        .await
        .expect("bad cap");
    assert_eq!(bad_cap.status, 403);

    // Unknown field rejected by #[serde(deny_unknown_fields)].
    let unknown_field = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/redis/auth",
                "unit": "redis.service",
                "machine": "aspen1",
                "extra_bogus_field": true
            }),
        )
        .await
        .expect("unknown field");
    assert_eq!(unknown_field.status, 400);

    server.shutdown().await;
}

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

#[cfg(unix)]
#[tokio::test]
async fn unix_socket_so_peercred_enforces_uid_allowlist_mode_0660_and_symlink_safety() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().expect("tempdir");
    let state_dir = dir.path().join("state");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x5a; 32]);
    let store = std::sync::Arc::new(crate::VaultStore::open_with_kek(&state_dir, kek).expect("open store"));
    let service = crate::VaultAuthorityService::new(std::sync::Arc::clone(&store));

    // Seed a secret authorized for machine="aspen1" unit="aspen-agent.service".
    let id = molten_vault_core::SecretId::parse("shared/unix/peercred-secret").expect("secret id");
    let env = store.seal_for_put(&id, 1, b"KERNEL_VERIFIED_SECRET", 1_000).expect("seal");
    let acl = molten_vault_core::SecretAcl {
        allowed_machines: std::collections::BTreeSet::from([String::from("aspen1")]),
        allowed_units: std::collections::BTreeSet::from([String::from("aspen-agent.service")]),
        max_lease_secs: 600,
        allow_offline_cache: false,
    };
    store
        .put_or_rotate(molten_vault_core::PutSecretInput {
            id,
            envelope: env,
            acl,
            actor: "ops",
            now_ms: 1_000,
        })
        .expect("put secret");

    // 1. Symlink parent directory must be rejected fail-closed.
    let real_parent = dir.path().join("real-parent");
    std::fs::create_dir(&real_parent).expect("mkdir real parent");
    let link_parent = dir.path().join("link-parent");
    std::os::unix::fs::symlink(&real_parent, &link_parent).expect("symlink parent");
    assert!(
        crate::VaultUnixServer::bind(
            link_parent.join("vault.sock"),
            std::sync::Arc::new(crate::PeerCredentialPolicy::new()),
            service.clone(),
        )
        .await
        .is_err()
    );

    // 2. Deny-all allowlist rejects our real kernel UID fail-closed with 403.
    let sock_denied = real_parent.join("vault-denied.sock");
    let denied_server = crate::VaultUnixServer::bind(
        sock_denied.clone(),
        std::sync::Arc::new(crate::PeerCredentialPolicy::new()),
        service.clone(),
    )
    .await
    .expect("bind denied unix server");
    let mode = std::fs::metadata(&sock_denied).expect("sock meta").permissions().mode() & 0o777;
    assert_eq!(mode, crate::UNIX_SOCKET_MODE, "AF_UNIX socket must be 0660");

    let denied_reply = crate::send_unix_http_request(
        &sock_denied,
        hyper::Method::POST,
        "/v1/secrets/fetch",
        Some(&serde_json::json!({
            "id": "shared/unix/peercred-secret",
            "unit": "aspen-agent.service",
            "machine": "aspen1"
        })),
    )
    .await
    .expect("unix denied fetch");
    assert_eq!(denied_reply.status, 403);
    assert_eq!(denied_reply.body["error"]["code"], "vault_peercred_unauthorized");
    assert!(denied_reply.body.get("plaintext_b64").is_none());
    denied_server.shutdown().await;

    // 3. Determine our real kernel UID via a real AF_UNIX socketpair and enroll it as "aspen1".
    let (pair_a, _pair_b) = tokio::net::UnixStream::pair().expect("unix socketpair");
    let our_uid = pair_a.peer_cred().expect("peer_cred").uid();
    let mut allowlist = crate::PeerCredentialPolicy::new();
    allowlist.allow_uid(our_uid, "aspen1").expect("allow current uid");

    let sock_allowed = real_parent.join("vault-allowed.sock");
    let allowed_server = crate::VaultUnixServer::bind(sock_allowed.clone(), std::sync::Arc::new(allowlist), service)
        .await
        .expect("bind allowed unix server");

    // Authorized UID fetches secret cleanly.
    let ok_reply = crate::send_unix_http_request(
        &sock_allowed,
        hyper::Method::POST,
        "/v1/secrets/fetch",
        Some(&serde_json::json!({
            "id": "shared/unix/peercred-secret",
            "unit": "aspen-agent.service"
        })),
    )
    .await
    .expect("unix allowed fetch");
    assert_eq!(ok_reply.status, 200);
    assert_eq!(decode_b64(&ok_reply.body, "plaintext_b64"), b"KERNEL_VERIFIED_SECRET");

    // Attempting to spoof another machine fails closed against SO_PEERCRED identity.
    let spoof_reply = crate::send_unix_http_request(
        &sock_allowed,
        hyper::Method::POST,
        "/v1/secrets/fetch",
        Some(&serde_json::json!({
            "id": "shared/unix/peercred-secret",
            "unit": "aspen-agent.service",
            "machine": "aspen2"
        })),
    )
    .await
    .expect("unix spoof fetch");
    assert_eq!(spoof_reply.status, 403);
    assert_eq!(spoof_reply.body["error"]["code"], "secret_machine_spoof");

    // Health endpoint is allowed for authenticated Unix peer.
    let health_reply = crate::send_unix_http_request(&sock_allowed, hyper::Method::GET, "/v1/secrets/health", None)
        .await
        .expect("unix health");
    assert_eq!(health_reply.status, 200);

    // Admin routes (/put, /restore-machine, /list, /audit) MUST fail closed with 403 even for an
    // allowlisted Unix fetch peer (no privilege escalation over AF_UNIX!).
    let put_denied = crate::send_unix_http_request(
        &sock_allowed,
        hyper::Method::POST,
        "/v1/secrets/put",
        Some(&serde_json::json!({
            "id": "shared/unix/escalated",
            "plaintext_b64": base64::engine::general_purpose::STANDARD.encode(b"rogue"),
            "acl": {
                "allowed_machines": ["aspen1"],
                "allowed_units": ["aspen-agent.service"],
                "max_lease_secs": 600,
                "allow_offline_cache": false
            }
        })),
    )
    .await
    .expect("unix put denied");
    assert_eq!(put_denied.status, 403);
    assert_eq!(put_denied.body["error"]["code"], "vault_unix_route_forbidden");

    let restore_denied = crate::send_unix_http_request(
        &sock_allowed,
        hyper::Method::POST,
        "/v1/secrets/restore-machine",
        Some(&serde_json::json!({ "machine": "aspen2" })),
    )
    .await
    .expect("unix restore denied");
    assert_eq!(restore_denied.status, 403);
    assert_eq!(restore_denied.body["error"]["code"], "vault_unix_route_forbidden");

    let list_denied = crate::send_unix_http_request(&sock_allowed, hyper::Method::GET, "/v1/secrets/list", None)
        .await
        .expect("unix list denied");
    assert_eq!(list_denied.status, 403);
    assert_eq!(list_denied.body["error"]["code"], "vault_unix_route_forbidden");

    allowed_server.shutdown().await;
}

#[test]
fn vault_store_raft_fencing_audit_journal_and_restart_recovery() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_dir = dir.path().join("state");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x33; 32]);
    let store = crate::VaultStore::open_with_kek(&state_dir, kek.clone()).expect("open store");

    let id = molten_vault_core::SecretId::parse("shared/raft/replicated-key").expect("id");
    let env = store.seal_for_put(&id, 1, b"RAFT_SECRET", 10_000).expect("seal");
    let acl = molten_vault_core::SecretAcl {
        allowed_machines: std::collections::BTreeSet::from([String::from("aspen1")]),
        allowed_units: std::collections::BTreeSet::from([String::from("worker.service")]),
        max_lease_secs: 600,
        allow_offline_cache: false,
    };

    store
        .apply_committed(1, 2, molten_vault_core::VaultLogCommand::PutSecret {
            id: id.clone(),
            envelope: env,
            acl,
            actor: String::from("leader"),
            now_ms: 10_000,
        })
        .expect("apply index 1 term 2");

    // Stale term (1 < 2) and duplicate index (1 <= 1) fail closed.
    assert!(
        store
            .apply_committed(2, 1, molten_vault_core::VaultLogCommand::RevokePrincipal {
                principal: String::from("aspen1"),
                grant_id: None,
                actor: String::from("stale"),
                reason: String::from("stale term"),
                now_ms: 11_000,
            },)
            .is_err()
    );
    assert_eq!(store.raft_watermark().expect("watermark"), (1, 2));

    // Commit principal revocation at index 2 term 2.
    store
        .apply_committed(2, 2, molten_vault_core::VaultLogCommand::RevokePrincipal {
            principal: String::from("aspen1"),
            grant_id: None,
            actor: String::from("security"),
            reason: String::from("rotated out"),
            now_ms: 12_000,
        })
        .expect("apply revoke");
    assert_eq!(store.raft_watermark().expect("watermark"), (2, 2));

    // Audit journal persisted to vault-audit.jsonl.
    let audit_raw = std::fs::read_to_string(store.audit_log_path()).expect("read vault-audit.jsonl");
    assert!(audit_raw.lines().count() >= 2);
    assert!(!audit_raw.contains("RAFT_SECRET"));

    // Reopen VaultStore from disk -> Raft watermark and revocation survive restart!
    let reopened = crate::VaultStore::open_with_kek(&state_dir, kek).expect("reopen store");
    assert_eq!(reopened.raft_watermark().expect("reopened watermark"), (2, 2));
    assert!(reopened.authorize_and_open(&id, "aspen1", "worker.service", None, 13_000).is_err());
}

#[cfg(unix)]
#[test]
fn declarative_config_symlink_admits_mantle_and_nix_store_peer_map_and_rejects_escapes() {
    let dir = tempfile::tempdir().expect("tempdir");
    let canonical_root = std::fs::canonicalize(dir.path()).expect("canonicalize tempdir");
    let mantle_root = canonical_root.join("mantle/store");
    let nix_root = canonical_root.join("nix/store");
    let mantle_root_str = mantle_root.to_str().expect("utf-8 mantle root");
    let nix_root_str = nix_root.to_str().expect("utf-8 nix root");
    let allowed_roots = [mantle_root_str, nix_root_str];

    let peer_key = ::iroh::SecretKey::from_bytes(&[0x42; 32]);
    let peer_id = peer_key.public();
    let peer_json = serde_json::json!({
        peer_id.to_string(): "aspen2",
    })
    .to_string();

    // 1. Canonical /mantle/store/<32-char-hash>-onixos-system-aspen2/etc/aspen-vault/peer-map.json
    //    reached through an OnixOS-style /etc -> ../static -> store symlink chain is ACCEPTED.
    let mantle_target =
        mantle_root.join("0123456789abcdef0123456789abcdef-onixos-system-aspen2/etc/aspen-vault/peer-map.json");
    std::fs::create_dir_all(mantle_target.parent().expect("mantle parent")).expect("create mantle store dir");
    std::fs::write(&mantle_target, &peer_json).expect("write mantle peer-map");

    let etc_dir = canonical_root.join("etc/aspen-vault");
    let static_dir = canonical_root.join("etc/static/aspen-vault");
    std::fs::create_dir_all(&etc_dir).expect("create etc");
    std::fs::create_dir_all(&static_dir).expect("create static");
    let static_mantle_link = static_dir.join("peer-map-mantle.json");
    let etc_mantle_link = etc_dir.join("peer-map-mantle.json");
    std::os::unix::fs::symlink(&mantle_target, &static_mantle_link).expect("symlink static->mantle");
    std::os::unix::fs::symlink("../static/aspen-vault/peer-map-mantle.json", &etc_mantle_link)
        .expect("symlink etc->static");

    let loaded_mantle = crate::VaultPeerMap::load_json_file_with_roots(&etc_mantle_link, &allowed_roots)
        .expect("mantle store symlink peer-map must be accepted");
    assert_eq!(loaded_mantle.machine_for(&peer_id), Some("aspen2"));

    // 2. Canonical /nix/store/<32-char-hash>-onixos-system-aspen2/etc/aspen-vault/peer-map.json is
    //    still ACCEPTED.
    let nix_target =
        nix_root.join("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-onixos-system-aspen2/etc/aspen-vault/peer-map.json");
    std::fs::create_dir_all(nix_target.parent().expect("nix parent")).expect("create nix store dir");
    std::fs::write(&nix_target, &peer_json).expect("write nix peer-map");

    let etc_nix_link = etc_dir.join("peer-map-nix.json");
    std::os::unix::fs::symlink(&nix_target, &etc_nix_link).expect("symlink etc->nix");
    let loaded_nix = crate::VaultPeerMap::load_json_file_with_roots(&etc_nix_link, &allowed_roots)
        .expect("nix store symlink peer-map must be accepted");
    assert_eq!(loaded_nix.machine_for(&peer_id), Some("aspen2"));

    // 3. Production narrow-waist validator accepts exact production /mantle/store and /nix/store
    //    targets and rejects /tmp, /var, /home, relative paths, control bytes, and traversal.
    assert!(molten_vault_core::is_canonical_store_subpath(
        "/mantle/store/0123456789abcdef0123456789abcdef-onixos-system-aspen2/etc/aspen-vault/peer-map.json"
    ));
    assert!(molten_vault_core::is_canonical_store_subpath(
        "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-onixos-system-aspen2/etc/aspen-vault/peer-map.json"
    ));
    assert!(!molten_vault_core::is_canonical_store_subpath("/tmp/peer-map.json"));
    assert!(!molten_vault_core::is_canonical_store_subpath("/mantle/store/../etc/shadow"));

    // 4. Symlink targeting /tmp/... is REJECTED fail-closed by production VaultPeerMap::load_json_file.
    let tmp_target = canonical_root.join("outside-peer-map.json");
    std::fs::write(&tmp_target, &peer_json).expect("write outside peer-map");
    let tmp_link = etc_dir.join("peer-map-tmp.json");
    std::os::unix::fs::symlink(&tmp_target, &tmp_link).expect("symlink etc->tmp");
    let tmp_err = crate::VaultPeerMap::load_json_file(&tmp_link)
        .expect_err("symlink targeting /tmp/... must be rejected fail-closed");
    assert!(tmp_err.contains("must reside inside /mantle/store or /nix/store"), "unexpected error: {tmp_err}");

    // 5. Symlink targeting /mantle/store/../etc/shadow is REJECTED fail-closed.
    let traversal_link = etc_dir.join("peer-map-traversal.json");
    std::os::unix::fs::symlink("/mantle/store/../etc/shadow", &traversal_link).expect("symlink traversal");
    let traversal_err = crate::VaultPeerMap::load_json_file(&traversal_link)
        .expect_err("symlink targeting /mantle/store/../etc/shadow must be rejected fail-closed");
    assert!(traversal_err.contains("path traversal"), "unexpected error: {traversal_err}");

    // 6. Direct path containing traversal or NUL/control bytes is REJECTED fail-closed.
    let direct_traversal = crate::VaultPeerMap::load_json_file(std::path::Path::new("/mantle/store/../etc/shadow"))
        .expect_err("direct traversal path must be rejected fail-closed");
    assert!(direct_traversal.contains("path traversal"), "unexpected error: {direct_traversal}");

    let control_err = crate::VaultPeerMap::load_json_file(std::path::Path::new("/mantle/store/bad\npath"))
        .expect_err("control byte path must be rejected fail-closed");
    assert!(control_err.contains("control bytes"), "unexpected error: {control_err}");

    // 7. UKI policy and Unix peer allowlist also reject symlinks targeting outside /mantle/store and
    //    /nix/store.
    assert!(crate::load_uki_policy_file(&tmp_link).is_err());
    assert!(crate::PeerCredentialPolicy::load_json_file(&tmp_link).is_err());
}

#[test]
fn secret_and_mutable_state_guards_reject_both_nix_store_and_mantle_store() {
    let kek = molten_vault_core::ClusterKek::from_bytes([0x77; 32]);

    for forbidden_store in [
        "/mantle/store/0123456789abcdef0123456789abcdef-pkg/vault-state",
        "/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-pkg/vault-state",
        "/mantle/store",
        "/nix/store",
        "/tmp/../mantle/store/secret",
        "/var/lib/../../nix/store/secret",
    ] {
        let path = std::path::Path::new(forbidden_store);
        let state_err = crate::VaultStore::open_with_kek(path, kek.clone())
            .expect_err("state_dir inside immutable store must fail closed");
        assert!(state_err.contains("immutable store"), "unexpected state_dir error: {state_err}");

        let kek_err = crate::load_kek_file(path).expect_err("kek_file inside immutable store must fail closed");
        assert!(kek_err.contains("immutable store"), "unexpected kek_file error: {kek_err}");

        let share_err =
            crate::load_kek_share_file(path).expect_err("kek_share inside immutable store must fail closed");
        assert!(share_err.contains("immutable store"), "unexpected kek_share error: {share_err}");

        let out_err = crate::write_kek_shares_dir(&kek, 2, 3, path)
            .expect_err("share out_dir inside immutable store must fail closed");
        assert!(out_err.contains("immutable store"), "unexpected out_dir error: {out_err}");

        let iroh_err =
            crate::load_iroh_secret_key(path).expect_err("iroh_key_file inside immutable store must fail closed");
        assert!(iroh_err.contains("immutable store"), "unexpected iroh_key_file error: {iroh_err}");

        #[cfg(unix)]
        {
            let sock_err = crate::validate_symlink_safe_socket_path(path)
                .expect_err("unix_socket_path inside immutable store must fail closed");
            assert!(sock_err.contains("immutable store"), "unexpected socket error: {sock_err}");
        }
    }

    #[cfg(unix)]
    {
        let dir = tempfile::tempdir().expect("tempdir");
        let real_dir = dir.path().join("real-state");
        std::fs::create_dir(&real_dir).expect("create real state dir");
        let link_dir = dir.path().join("link-state");
        std::os::unix::fs::symlink(&real_dir, &link_dir).expect("symlink state dir");
        let link_state_err =
            crate::VaultStore::open_with_kek(&link_dir, kek.clone()).expect_err("symlink state_dir must fail closed");
        assert!(link_state_err.contains("must not be a symlink"), "unexpected error: {link_state_err}");

        let real_kek = dir.path().join("real.kek");
        std::fs::write(&real_kek, format!("{}\n", kek.to_hex())).expect("write real kek");
        let link_kek = dir.path().join("link.kek");
        std::os::unix::fs::symlink(&real_kek, &link_kek).expect("symlink kek");
        assert!(crate::load_kek_file(&link_kek).is_err());

        let iroh_key = ::iroh::SecretKey::from_bytes(&[0x99; 32]);
        let real_iroh = dir.path().join("real.iroh");
        std::fs::write(&real_iroh, iroh_key.to_bytes()).expect("write real iroh");
        let link_iroh = dir.path().join("link.iroh");
        std::os::unix::fs::symlink(&real_iroh, &link_iroh).expect("symlink iroh");
        assert!(crate::load_iroh_secret_key(&link_iroh).is_err());
    }
}
