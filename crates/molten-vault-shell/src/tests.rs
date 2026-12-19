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
        lease_id: None,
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
                lease_id: None,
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
        lease_id: None,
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

#[tokio::test]
async fn five_node_http_and_iroh_vault_replication_quorum_survival_and_rejoin_catchup() {
    let dir = tempfile::tempdir().expect("tempdir");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x5e; 32]);
    let names = ["aspen1", "aspen2", "aspen3", "britton-desktop", "britton-mac-pro"];
    let secret_v1 = b"FIVE_NODE_HA_SECRET_V1_ALPHA_999";
    let secret_v2 = b"FIVE_NODE_HA_SECRET_V2_OMEGA_888";

    let iroh_keys: Vec<::iroh::SecretKey> = (0..names.len())
        .map(|idx| ::iroh::SecretKey::from_bytes(&[u8::try_from(idx + 11).expect("seed"); 32]))
        .collect();

    // Pinned replica set with Ed25519 public keys (strictly separate from general client peer_map!).
    let mut replica_peers = std::collections::BTreeMap::new();
    for (name, key) in names.iter().zip(iroh_keys.iter()) {
        replica_peers.insert((*name).to_owned(), Some(key.public()));
    }

    let mut stores = Vec::new();
    let mut http_servers = Vec::new();
    for (idx, name) in names.iter().enumerate() {
        let sdir = dir.path().join(name);
        let store = std::sync::Arc::new(
            crate::VaultStore::open_with_kek_and_node_id(&sdir, kek.clone(), name)
                .expect("open node store")
                .with_node_signing_key(iroh_keys[idx].clone()),
        );
        let svc =
            crate::VaultAuthorityService::new(std::sync::Arc::clone(&store)).with_replica_peers(replica_peers.clone());
        let addr: std::net::SocketAddr = "127.0.0.1:0".parse().expect("loopback");
        let srv = crate::VaultHttpServer::bind(addr, svc).await.expect("bind node http");
        stores.push(store);
        http_servers.push(Some(srv));
    }

    // Bind Iroh `/onix/vault/1` on node 0 (`aspen1`), enrolling both the 5 replicas AND a
    // non-replica client (`creds-agent-only`) in `peer_map` — ONLY the 5 replicas are in
    // `replica_peers`!
    let creds_agent_key = ::iroh::SecretKey::from_bytes(&[0x77; 32]);
    let mut peer_map = crate::VaultPeerMap::new();
    for (name, key) in names.iter().zip(iroh_keys.iter()) {
        peer_map.insert(key.public(), (*name).to_owned()).expect("enroll iroh replica");
    }
    peer_map.insert(creds_agent_key.public(), String::from("creds-agent-only")).expect("enroll client");
    let leader_svc =
        crate::VaultAuthorityService::new(std::sync::Arc::clone(&stores[0])).with_replica_peers(replica_peers.clone());
    let leader_iroh = crate::VaultIrohServer::bind(
        Some("127.0.0.1:0".parse().expect("udp loopback")),
        iroh_keys[0].clone(),
        std::sync::Arc::new(peer_map),
        leader_svc.clone(),
    )
    .await
    .expect("bind leader iroh");

    // B1 + N2 security gate checks:
    // 1. A non-replica client in `peer_map` (`creds-agent-only`) MUST be denied Sync, Status, and
    //    ReplicateEntry over Iroh `/onix/vault/1`!
    let creds_client = crate::VaultIrohClient::bind(creds_agent_key).await.expect("bind creds client");
    let denied_status = creds_client.vault_status(leader_iroh.endpoint_addr()).await;
    assert!(denied_status.is_err(), "non-replica client must be denied /onix/vault/1 Status");
    let denied_sync = creds_client.sync_from_peer(leader_iroh.endpoint_addr(), 0, None).await;
    assert!(denied_sync.is_err(), "non-replica client must be denied /onix/vault/1 Sync");

    // 2. Non-loopback HTTP requests to /v1/vault/{sync,replicate,status} MUST be denied!
    assert_eq!(leader_svc.handle_vault_status(None, false).status, 403);
    assert_eq!(
        leader_svc.handle_sync(br#"{"last_applied_index":0,"requester_node":"aspen2"}"#, None, false).status,
        403
    );
    assert_eq!(leader_svc.handle_replicate_entry(br#"{"entry":{}}"#, None, false).status, 400);

    let build_http_peers = |servers: &[Option<crate::VaultHttpServer>]| -> Vec<crate::VaultPeerEndpoint> {
        names
            .iter()
            .enumerate()
            .skip(1)
            .map(|(i, name)| match &servers[i] {
                Some(srv) => crate::VaultPeerEndpoint::Http {
                    machine: (*name).to_owned(),
                    url: format!("http://{}", srv.local_addr()),
                },
                None => crate::VaultPeerEndpoint::Http {
                    machine: (*name).to_owned(),
                    url: String::from("http://127.0.0.1:1"),
                },
            })
            .collect()
    };

    // 1. Put v1 on leader (aspen1) and replicate Ed25519-signed + MAC-authenticated entry to all 4
    //    peers (5/5 acked).
    let secret_id = molten_vault_core::SecretId::parse("shared/cluster/master").expect("id");
    let acl = molten_vault_core::SecretAcl {
        allowed_machines: names.iter().map(|s| (*s).to_owned()).collect(),
        allowed_units: std::collections::BTreeSet::from([String::from("aspen-agent.service")]),
        max_lease_secs: 600,
        allow_offline_cache: false,
    };
    let env_v1 = stores[0].seal_for_put(&secret_id, 1, secret_v1, 10_000).expect("seal v1");
    let (_notif1, entry1) = stores[0]
        .put_or_rotate_with_entry(molten_vault_core::PutSecretInput {
            id: secret_id.clone(),
            envelope: env_v1,
            acl: acl.clone(),
            actor: "ops",
            now_ms: 10_000,
        })
        .expect("leader put v1");
    assert!(entry1.leader_signature_hex.is_some());

    // B1 negative check: non-replica client or forged Ed25519 signature MUST be rejected!
    assert!(creds_client.replicate_entry_to_peer(leader_iroh.endpoint_addr(), &entry1).await.is_err());
    let mut forged_sig_entry = entry1.clone();
    forged_sig_entry.leader_signature_hex = Some(String::from("0").repeat(128));
    let forged_body = serde_json::to_vec(&serde_json::json!({ "entry": forged_sig_entry })).expect("json");
    let follower1_svc =
        crate::VaultAuthorityService::new(std::sync::Arc::clone(&stores[1])).with_replica_peers(replica_peers.clone());
    assert_eq!(follower1_svc.handle_replicate_entry(&forged_body, Some("aspen1"), false).status, 403);
    // Leader spoof: aspen2 cannot submit entry claiming leader_node == "aspen1".
    let legit_body = serde_json::to_vec(&serde_json::json!({ "entry": entry1 })).expect("json");
    assert_eq!(follower1_svc.handle_replicate_entry(&legit_body, Some("aspen2"), false).status, 403);

    let peers_all_up = build_http_peers(&http_servers);
    let rep1 = crate::replicate_entry_to_peers(&entry1, &peers_all_up, None).await;
    assert!(rep1.quorum_met);
    assert_eq!(rep1.acked_nodes, 5);
    assert_eq!(rep1.quorum_required, 3);

    let root_v1 = stores[0].replication_status().expect("status").catalog_root_blake3;
    for store in &stores {
        assert_eq!(store.replication_status().expect("status").catalog_root_blake3, root_v1);
        let (_auth, pt) = store
            .authorize_and_open(&secret_id, "aspen2", "aspen-agent.service", None, 10_500)
            .expect("local replica open v1");
        assert_eq!(pt.as_bytes(), secret_v1);
    }

    // 2. Take 2 nodes offline (`britton-desktop` & `britton-mac-pro`) — 3-of-5 quorum survives!
    http_servers[3].take().expect("srv3").shutdown().await;
    http_servers[4].take().expect("srv4").shutdown().await;
    let peers_two_down = build_http_peers(&http_servers);

    let env_v2 = stores[0].seal_for_put(&secret_id, 2, secret_v2, 20_000).expect("seal v2");
    let (_notif2, entry2) = stores[0]
        .put_or_rotate_with_entry(molten_vault_core::PutSecretInput {
            id: secret_id.clone(),
            envelope: env_v2,
            acl,
            actor: "ops",
            now_ms: 20_000,
        })
        .expect("leader rotate v2");
    let (_lease, entry3) = stores[0]
        .issue_lease(&molten_vault_core::IssueLeaseInput {
            id: &secret_id,
            machine: "aspen2",
            unit: "aspen-agent.service",
            requested_ttl_secs: Some(300),
            actor: "ops",
            now_ms: 21_000,
        })
        .expect("leader issue lease");

    let rep2 = crate::replicate_entry_to_peers(&entry2, &peers_two_down, None).await;
    assert!(rep2.quorum_met, "3-of-5 quorum must survive 2 nodes down: {rep2:?}");
    assert_eq!(rep2.acked_nodes, 3);
    assert_eq!(rep2.failed_peers.len(), 2);

    let rep3 = crate::replicate_entry_to_peers(&entry3, &peers_two_down, None).await;
    assert!(rep3.quorum_met);
    assert_eq!(rep3.acked_nodes, 3);

    let leader_root = stores[0].replication_status().expect("leader status").catalog_root_blake3;
    assert_eq!(stores[1].replication_status().expect("s1").catalog_root_blake3, leader_root);
    assert_eq!(stores[2].replication_status().expect("s2").catalog_root_blake3, leader_root);

    // 3. `britton-desktop` rejoins and catches up via loopback HTTP `/v1/vault/sync` incremental
    //    entries!
    let leader_http_peer = vec![crate::VaultPeerEndpoint::Http {
        machine: String::from("aspen1"),
        url: format!("http://{}", http_servers[0].as_ref().expect("srv0").local_addr()),
    }];
    let catchup_n3 = crate::catch_up_store_from_peers(&stores[3], &leader_http_peer, None)
        .await
        .expect("node 3 HTTP delta catch-up");
    assert!(!catchup_n3.used_snapshot);
    assert_eq!(catchup_n3.applied_count, 2);
    assert_eq!(catchup_n3.last_applied_index, 3);
    assert_eq!(catchup_n3.catalog_root_blake3, leader_root);
    let (_auth, pt_n3) = stores[3]
        .authorize_and_open(&secret_id, "britton-desktop", "aspen-agent.service", None, 22_000)
        .expect("node 3 open v2");
    assert_eq!(pt_n3.as_bytes(), secret_v2);

    // 4. Leader compacts log through index 2; `britton-mac-pro` rejoins and catches up over
    //    authenticated direct-LAN Iroh `/onix/vault/1` via Ed25519-signed verified full snapshot!
    assert_eq!(stores[0].compact_log_through(2).expect("compact leader log"), 2);
    let iroh_client_n4 = crate::VaultIrohClient::bind(iroh_keys[4].clone()).await.expect("bind n4 iroh client");
    let leader_iroh_peer = vec![crate::VaultPeerEndpoint::Iroh {
        machine: String::from("aspen1"),
        addr: leader_iroh.endpoint_addr(),
    }];
    let catchup_n4 = crate::catch_up_store_from_peers(&stores[4], &leader_iroh_peer, Some(&iroh_client_n4))
        .await
        .expect("node 4 Iroh snapshot catch-up");
    assert!(catchup_n4.used_snapshot);
    assert_eq!(catchup_n4.last_applied_index, 3);
    assert_eq!(catchup_n4.catalog_root_blake3, leader_root);
    let (_auth, pt_n4) = stores[4]
        .authorize_and_open(&secret_id, "britton-mac-pro", "aspen-agent.service", None, 22_000)
        .expect("node 4 open v2");
    assert_eq!(pt_n4.as_bytes(), secret_v2);

    // 5. Verify ZERO plaintext bytes exist anywhere on disk across all 5 state directories!
    assert!(!scan_dir_for_substring(dir.path(), secret_v1));
    assert!(!scan_dir_for_substring(dir.path(), secret_v2));

    creds_client.close().await;
    iroh_client_n4.close().await;
    leader_iroh.shutdown().await;
    for srv in http_servers.into_iter().flatten() {
        srv.shutdown().await;
    }
}

#[tokio::test]
async fn three_of_five_shamir_peer_unseal_iroh_signed_boot_attestation_and_subset_retry() {
    let dir = tempfile::tempdir().expect("tempdir");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x9d; 32]);
    let kek_hex = kek.to_hex();
    let shares_dir = dir.path().join("shares-3of5");
    let summary = crate::write_kek_shares_dir(&kek, 3, 5, &shares_dir).expect("split 3-of-5");
    assert_eq!(summary.share_files.len(), 5);

    let share_paths: Vec<std::path::PathBuf> = (1..=5).map(|i| shares_dir.join(format!("share-{i}.json"))).collect();
    let approved_uki = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";
    let rogue_uki = "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff";
    let mut uki_policy = molten_vault_core::ApprovedUkiPolicy::new(true);
    uki_policy
        .approve_machine_uki("aspen1", molten_vault_core::ApprovedUkiHash::parse(approved_uki).expect("hash"))
        .expect("approve aspen1");

    // Pinned boot-attestation authority Ed25519 keypair (only public key is pinned on peers).
    let boot_authority_key = ::iroh::SecretKey::from_bytes(&[0xab; 32]);
    let rogue_authority_key = ::iroh::SecretKey::from_bytes(&[0xcd; 32]);
    let boot_authority_pubkey = boot_authority_key.public();

    let aspen1_iroh_key = ::iroh::SecretKey::from_bytes(&[0x31; 32]);
    let intruder_iroh_key = ::iroh::SecretKey::from_bytes(&[0x39; 32]);
    let mut peer_map = crate::VaultPeerMap::new();
    peer_map.insert(aspen1_iroh_key.public(), String::from("aspen1")).expect("enroll aspen1");
    peer_map.insert(intruder_iroh_key.public(), String::from("intruder")).expect("enroll intruder");
    let shared_peer_map = std::sync::Arc::new(peer_map);

    let spawn_iroh_share_peer = |name: &'static str,
                                 key_byte: u8,
                                 share: molten_vault_core::KekShare,
                                 store_kek: molten_vault_core::ClusterKek,
                                 require_policy: bool| {
        let pdir = dir.path().join(name);
        let uki = uki_policy.clone();
        let pmap = std::sync::Arc::clone(&shared_peer_map);
        async move {
            let store = std::sync::Arc::new(
                crate::VaultStore::open_with_kek_and_node_id(&pdir, store_kek, name).expect("open peer store"),
            );
            let mut cfg =
                crate::UnsealPeerConfig::new(share, std::collections::BTreeSet::from([String::from("aspen1")]))
                    .expect("unseal cfg");
            if require_policy {
                cfg = cfg.with_boot_attestation_authority(boot_authority_pubkey).with_min_generation(42);
            }
            let mut svc = crate::VaultAuthorityService::new(std::sync::Arc::clone(&store)).with_unseal_config(cfg);
            if require_policy {
                svc = svc.with_uki_policy(uki);
            }
            let iroh_srv = crate::VaultIrohServer::bind(
                Some("127.0.0.1:0".parse().expect("udp")),
                ::iroh::SecretKey::from_bytes(&[key_byte; 32]),
                pmap,
                svc.clone(),
            )
            .await
            .expect("bind iroh peer");
            (store, svc, iroh_srv)
        }
    };

    // Peer 2 (`aspen2`, share-2) and Peer 3 (`aspen3`, share-3): honest peers enforcing UKI + gen
    // strictly via Ed25519-signed `SignedBootAttestation`!
    let (peer2_store, peer2_svc, peer2_iroh) = spawn_iroh_share_peer(
        "aspen2",
        0x32,
        crate::load_kek_share_file(&share_paths[1]).expect("share 2"),
        kek.clone(),
        true,
    )
    .await;
    let (peer3_store, _peer3_svc, peer3_iroh) = spawn_iroh_share_peer(
        "aspen3",
        0x33,
        crate::load_kek_share_file(&share_paths[2]).expect("share 3"),
        kek.clone(),
        true,
    )
    .await;

    // B2 gate checks:
    // 1. Plain HTTP `POST /v1/vault/unseal-share` MUST ALWAYS fail closed (403
    //    vault_unseal_iroh_required)!
    let peer2_http = crate::VaultHttpServer::bind("127.0.0.1:0".parse().expect("tcp"), peer2_svc.clone())
        .await
        .expect("bind http");
    let http_client = crate::VaultHttpClient::new(&format!("http://{}", peer2_http.local_addr())).expect("http client");
    let http_unseal = http_client
        .request_json_with_headers(
            hyper::Method::POST,
            "/v1/vault/unseal-share",
            Some(br#"{"requester_machine":"aspen1"}"#.to_vec()),
            &[(crate::http::VERIFIED_MACHINE_HEADER, "aspen1")],
        )
        .await
        .expect("http unseal attempt");
    assert_eq!(http_unseal.status, 403);
    assert_eq!(http_unseal.body["error"]["code"], "vault_unseal_iroh_required");
    // 2. Direct service call with `verified_machine == None` MUST fail closed!
    let unauth_resp = peer2_svc.handle_unseal_share(br#"{"requester_machine":"aspen1"}"#, None, crate::now_unix_ms());
    assert_eq!(unauth_resp.status, 403);
    assert_eq!(unauth_resp.body["error"]["code"], "vault_unseal_transport_unauthenticated");
    // 3. Client `unseal_kek_from_peers` refuses `VaultPeerEndpoint::Http` unconditionally!
    let http_only_err = crate::unseal_kek_from_peers(&crate::UnsealFromPeersInput {
        local_share_path: &share_paths[0],
        quorum_k: 3,
        requester_machine: "aspen1",
        boot_attestation: None,
        peers: &[crate::VaultPeerEndpoint::Http {
            machine: String::from("aspen2"),
            url: format!("http://{}", peer2_http.local_addr()),
        }],
        iroh_client: None,
    })
    .await
    .expect_err("HTTP unseal peer must be refused");
    assert!(http_only_err.contains("gathered 1 of 3"), "unexpected err: {http_only_err}");
    peer2_http.shutdown().await;

    // B3 gate checks over live mutually-authenticated Iroh `/onix/vault/1`:
    let now_ms = crate::now_unix_ms();
    let valid_attest = crate::sign_boot_attestation(
        &boot_authority_key,
        "aspen1",
        approved_uki,
        42,
        now_ms.saturating_sub(60_000),
        now_ms.saturating_add(600_000),
    )
    .expect("valid attestation");
    let rogue_signed_attest = crate::sign_boot_attestation(
        &rogue_authority_key,
        "aspen1",
        approved_uki,
        42,
        now_ms.saturating_sub(60_000),
        now_ms.saturating_add(600_000),
    )
    .expect("rogue signed attestation");
    let expired_attest = crate::sign_boot_attestation(&boot_authority_key, "aspen1", approved_uki, 42, 1_000, 2_000)
        .expect("expired attestation");
    let wrong_machine_attest = crate::sign_boot_attestation(
        &boot_authority_key,
        "aspen2",
        approved_uki,
        42,
        now_ms.saturating_sub(60_000),
        now_ms.saturating_add(600_000),
    )
    .expect("wrong machine attestation");
    let bad_uki_attest = crate::sign_boot_attestation(
        &boot_authority_key,
        "aspen1",
        rogue_uki,
        42,
        now_ms.saturating_sub(60_000),
        now_ms.saturating_add(600_000),
    )
    .expect("bad uki attestation");
    let old_gen_attest = crate::sign_boot_attestation(
        &boot_authority_key,
        "aspen1",
        approved_uki,
        41,
        now_ms.saturating_sub(60_000),
        now_ms.saturating_add(600_000),
    )
    .expect("old gen attestation");

    let aspen1_client = crate::VaultIrohClient::bind(aspen1_iroh_key).await.expect("bind aspen1 iroh client");
    let intruder_client = crate::VaultIrohClient::bind(intruder_iroh_key).await.expect("bind intruder client");

    // 1. Unallowlisted Iroh peer (`intruder`) denied even with valid-looking request.
    assert!(
        intruder_client
            .fetch_unseal_share(peer2_iroh.endpoint_addr(), &crate::UnsealShareRequest {
                requester_machine: String::from("intruder"),
                expected_commitment_blake3: None,
                boot_attestation: Some(valid_attest.clone()),
            })
            .await
            .is_err()
    );
    // 2. Peer-spoof (`intruder` claiming `requester_machine == "aspen1"`) denied.
    assert!(
        intruder_client
            .fetch_unseal_share(peer2_iroh.endpoint_addr(), &crate::UnsealShareRequest {
                requester_machine: String::from("aspen1"),
                expected_commitment_blake3: None,
                boot_attestation: Some(valid_attest.clone()),
            })
            .await
            .is_err()
    );
    // 3. Missing, wrong-authority-signed, expired, wrong-machine, bad-UKI, and old-gen attestations
    //    MUST ALL fail closed!
    for (label, att) in [
        ("missing", None),
        ("rogue_authority", Some(rogue_signed_attest)),
        ("expired", Some(expired_attest)),
        ("wrong_machine", Some(wrong_machine_attest)),
        ("unapproved_uki", Some(bad_uki_attest)),
        ("old_generation", Some(old_gen_attest)),
    ] {
        let res = aspen1_client
            .fetch_unseal_share(peer2_iroh.endpoint_addr(), &crate::UnsealShareRequest {
                requester_machine: String::from("aspen1"),
                expected_commitment_blake3: Some(summary.commitment_blake3.clone()),
                boot_attestation: att,
            })
            .await;
        assert!(res.is_err(), "boot attestation case `{label}` must be rejected");
    }

    // Wrong-KEK peer (wrong BLAKE3 commitment) and Tampered-payload peer (matching commitment
    // header, flipped payload byte!) both served over Iroh `/onix/vault/1`:
    let wrong_kek = molten_vault_core::ClusterKek::from_bytes([0xee; 32]);
    let wrong_dir = dir.path().join("wrong-shares");
    let _ = crate::write_kek_shares_dir(&wrong_kek, 3, 5, &wrong_dir).expect("wrong split");
    let wrong_share = crate::load_kek_share_file(&wrong_dir.join("share-4.json")).expect("wrong share");
    let (_ws, _wsvc, wrong_iroh) = spawn_iroh_share_peer("rogue-peer", 0x34, wrong_share, wrong_kek, false).await;

    let mut tampered_share = crate::load_kek_share_file(&share_paths[3]).expect("share 4");
    tampered_share.payload[0] ^= 0xff;
    let (_ts, _tsvc, tampered_iroh) =
        spawn_iroh_share_peer("tampered-peer", 0x35, tampered_share, kek.clone(), false).await;

    // Fail-closed test: ONLY tampered-peer + aspen2 (only 2 honest shares total -> 3-of-5 fails!).
    let insufficient_honest = crate::unseal_kek_from_peers(&crate::UnsealFromPeersInput {
        local_share_path: &share_paths[0],
        quorum_k: 3,
        requester_machine: "aspen1",
        boot_attestation: Some(&valid_attest),
        peers: &[
            crate::VaultPeerEndpoint::Iroh {
                machine: String::from("tampered-peer"),
                addr: tampered_iroh.endpoint_addr(),
            },
            crate::VaultPeerEndpoint::Iroh {
                machine: String::from("aspen2"),
                addr: peer2_iroh.endpoint_addr(),
            },
        ],
        iroh_client: Some(&aspen1_client),
    })
    .await
    .expect_err("tampered share without honest replacement must fail BLAKE3 commitment");
    assert!(insufficient_honest.contains("commitment"), "unexpected err: {insufficient_honest}");

    // N1 Byzantine subset retry test: tampered-peer is FIRST, rogue-peer is SECOND, followed by
    // honest `aspen2` and `aspen3`! `unseal_kek_from_peers` collects all shares, detects the
    // tampered subset fails BLAKE3 commitment, retries the honest 3-subset (`share-1 + share-2 +
    // share-3`), and reconstructs the exact ClusterKek in zeroized RAM!
    let unsealed = crate::unseal_kek_from_peers(&crate::UnsealFromPeersInput {
        local_share_path: &share_paths[0],
        quorum_k: 3,
        requester_machine: "aspen1",
        boot_attestation: Some(&valid_attest),
        peers: &[
            crate::VaultPeerEndpoint::Iroh {
                machine: String::from("tampered-peer"),
                addr: tampered_iroh.endpoint_addr(),
            },
            crate::VaultPeerEndpoint::Iroh {
                machine: String::from("rogue-peer"),
                addr: wrong_iroh.endpoint_addr(),
            },
            crate::VaultPeerEndpoint::Iroh {
                machine: String::from("aspen2"),
                addr: peer2_iroh.endpoint_addr(),
            },
            crate::VaultPeerEndpoint::Iroh {
                machine: String::from("aspen3"),
                addr: peer3_iroh.endpoint_addr(),
            },
        ],
        iroh_client: Some(&aspen1_client),
    })
    .await
    .expect("3-of-5 Iroh peer unseal must recover past tampered share via honest subset retry");

    assert_eq!(unsealed.kek.as_bytes(), kek.as_bytes());
    assert_eq!(unsealed.provider_nodes, vec![String::from("aspen2"), String::from("aspen3")]);
    assert!(unsealed.rejected_peers.iter().any(|(name, _)| name == "rogue-peer"));
    assert!(unsealed.rejected_peers.iter().any(|(name, _)| name == "tampered-peer"));

    // Open aspen1 store using ONLY the in-RAM unsealed KEK -> verify ZERO raw KEK on disk!
    let aspen1_dir = dir.path().join("aspen1-unsealed-state");
    let aspen1_store =
        crate::VaultStore::open_with_kek_and_node_id(&aspen1_dir, unsealed.kek, "aspen1").expect("open aspen1");
    let id = molten_vault_core::SecretId::parse("machine:aspen1/boot/token").expect("id");
    let env = aspen1_store.seal_for_put(&id, 1, b"UNSEALED_OK", 1_000).expect("seal");
    let _ = aspen1_store
        .put_or_rotate(molten_vault_core::PutSecretInput {
            id: id.clone(),
            envelope: env,
            acl: molten_vault_core::SecretAcl {
                allowed_machines: std::collections::BTreeSet::new(),
                allowed_units: std::collections::BTreeSet::from([String::from("boot.service")]),
                max_lease_secs: 600,
                allow_offline_cache: false,
            },
            actor: "ops",
            now_ms: 1_000,
        })
        .expect("put");
    assert!(!scan_dir_for_substring(&aspen1_dir, kek.as_bytes()));
    assert!(!scan_dir_for_substring(&aspen1_dir, kek_hex.as_bytes()));
    assert!(!scan_dir_for_substring(&aspen1_dir, b"UNSEALED_OK"));

    // Verify signed VaultRevealReceipts were recorded on peer2 & peer3 for unseal-share decisions!
    let p2_receipts = peer2_store.reveal_receipts(30).expect("p2 receipts");
    assert!(p2_receipts.iter().any(|r| r.decision == molten_vault_core::VaultRevealDecision::Pass
        && molten_vault_core::verify_reveal_receipt_signature(peer2_store.receipt_signing_key(), r).is_ok()));
    assert!(p2_receipts.iter().any(|r| r.decision == molten_vault_core::VaultRevealDecision::Deny
        && molten_vault_core::verify_reveal_receipt_signature(peer2_store.receipt_signing_key(), r).is_ok()));

    let p3_receipts = peer3_store.reveal_receipts(10).expect("p3 receipts");
    assert_eq!(p3_receipts.len(), 1);
    assert_eq!(p3_receipts[0].decision, molten_vault_core::VaultRevealDecision::Pass);
    assert!(
        molten_vault_core::verify_reveal_receipt_signature(peer3_store.receipt_signing_key(), &p3_receipts[0]).is_ok()
    );

    intruder_client.close().await;
    aspen1_client.close().await;
    tampered_iroh.shutdown().await;
    wrong_iroh.shutdown().await;
    peer3_iroh.shutdown().await;
    peer2_iroh.shutdown().await;
}

#[tokio::test]
async fn ephemeral_lease_http_lifecycle_instant_revocation_signed_receipts_and_rotate_due() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_dir = dir.path().join("state");
    let kek_file = dir.path().join("cluster.kek");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x4a; 32]);
    std::fs::write(&kek_file, format!("{}\n", kek.to_hex())).expect("write kek");

    let (server, client, store) = spawn_http_vault(&state_dir, &kek_file).await;
    let secret_a = b"LEASE_ROTATE_SECRET_A_ORIG";
    let secret_b = b"LEASE_ROTATE_SECRET_B_ORIG";

    for (id, payload) in [("shared/svc/a", secret_a), ("shared/svc/b", secret_b)] {
        let put = client
            .post_json(
                "/v1/secrets/put",
                &serde_json::json!({
                    "id": id,
                    "plaintext_b64": base64::engine::general_purpose::STANDARD.encode(payload),
                    "acl": {
                        "allowed_machines": ["aspen2", "aspen3"],
                        "allowed_units": ["svc.service"],
                        "max_lease_secs": 300,
                        "allow_offline_cache": false
                    }
                }),
            )
            .await
            .expect("put");
        assert_eq!(put.status, 200);
        assert_eq!(put.body["version"], 1);
    }

    // 1. Issue ephemeral lease via HTTP `/v1/secrets/lease-issue` and validate.
    let issued = client
        .post_json(
            "/v1/secrets/lease-issue",
            &serde_json::json!({
                "id": "shared/svc/a",
                "machine": "aspen2",
                "unit": "svc.service",
                "ttl_secs": 120
            }),
        )
        .await
        .expect("lease issue");
    assert_eq!(issued.status, 200);
    let lease_id = issued.body["lease"]["lease_id"].as_str().expect("lease_id").to_owned();

    let validated = client
        .post_json(
            "/v1/secrets/lease-validate",
            &serde_json::json!({
                "lease_id": lease_id,
                "id": "shared/svc/a",
                "machine": "aspen2",
                "unit": "svc.service"
            }),
        )
        .await
        .expect("lease validate");
    assert_eq!(validated.status, 200);
    assert_eq!(validated.body["valid"], true);

    // 2. Fetch secret using lease_id -> verifies signed VaultRevealReceipt!
    let fetched = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/svc/a",
                "machine": "aspen2",
                "unit": "svc.service",
                "lease_id": lease_id
            }),
        )
        .await
        .expect("fetch with lease");
    assert_eq!(fetched.status, 200);
    assert_eq!(decode_b64(&fetched.body, "plaintext_b64"), secret_a);
    let receipt: molten_vault_core::VaultRevealReceipt =
        serde_json::from_value(fetched.body["reveal_receipt"].clone()).expect("decode receipt");
    assert_eq!(receipt.lease_id.as_deref(), Some(lease_id.as_str()));
    assert!(molten_vault_core::verify_reveal_receipt_signature(store.receipt_signing_key(), &receipt).is_ok());

    // 3. Revoke machine aspen2 -> immediately invalidates the active lease!
    let revoked = client
        .post_json("/v1/secrets/revoke-machine", &serde_json::json!({ "machine": "aspen2", "reason": "compromised" }))
        .await
        .expect("revoke");
    assert_eq!(revoked.status, 200);

    let denied_validate = client
        .post_json(
            "/v1/secrets/lease-validate",
            &serde_json::json!({
                "lease_id": lease_id,
                "id": "shared/svc/a",
                "machine": "aspen2",
                "unit": "svc.service"
            }),
        )
        .await
        .expect("validate after revoke");
    assert_eq!(denied_validate.status, 403);

    // Restore aspen2 -> pre-revocation lease remains revoked!
    let restored = client
        .post_json("/v1/secrets/restore-machine", &serde_json::json!({ "machine": "aspen2" }))
        .await
        .expect("restore");
    assert_eq!(restored.status, 200);
    let still_revoked = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/svc/a",
                "machine": "aspen2",
                "unit": "svc.service",
                "lease_id": lease_id
            }),
        )
        .await
        .expect("fetch with old revoked lease");
    assert_eq!(still_revoked.status, 403);

    // 4. `rotate-due` dry_run -> rekey_only (v1 -> v2 preserving plaintext) -> fresh rotation (v2 ->
    //    v3).
    let dry = client
        .post_json("/v1/secrets/rotate-due", &serde_json::json!({ "max_age_secs": 0, "dry_run": true }))
        .await
        .expect("dry run");
    assert_eq!(dry.status, 200);
    assert_eq!(dry.body["due_count"], 2);
    assert_eq!(dry.body["rotated_count"], 0);

    let rekey = client
        .post_json("/v1/secrets/rotate-due", &serde_json::json!({ "max_age_secs": 0, "rekey_only": true }))
        .await
        .expect("rekey rotate-due");
    assert_eq!(rekey.status, 200);
    assert_eq!(rekey.body["rotated_count"], 2);
    let rekey_json = serde_json::to_string(&rekey.body).expect("json");
    assert!(!rekey_json.contains("LEASE_ROTATE_SECRET_A_ORIG"));

    let fetch_v2 = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({ "id": "shared/svc/a", "machine": "aspen3", "unit": "svc.service" }),
        )
        .await
        .expect("fetch v2");
    assert_eq!(fetch_v2.status, 200);
    assert_eq!(fetch_v2.body["version"], 2);
    assert_eq!(decode_b64(&fetch_v2.body, "plaintext_b64"), secret_a);

    let regen = client
        .post_json("/v1/secrets/rotate-due", &serde_json::json!({ "max_age_secs": 0 }))
        .await
        .expect("regen rotate-due");
    assert_eq!(regen.status, 200);
    assert_eq!(regen.body["rotated_count"], 2);

    let fetch_v3 = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({ "id": "shared/svc/a", "machine": "aspen3", "unit": "svc.service" }),
        )
        .await
        .expect("fetch v3");
    assert_eq!(fetch_v3.status, 200);
    assert_eq!(fetch_v3.body["version"], 3);
    let rotated_bytes = decode_b64(&fetch_v3.body, "plaintext_b64");
    assert_eq!(rotated_bytes.len(), 64);
    assert_ne!(rotated_bytes, secret_a);

    // 5. Receipts endpoint returns signed Pass & Deny receipts with zero plaintext.
    let receipts_reply = client.get_json("/v1/secrets/receipts?limit=20").await.expect("receipts");
    assert_eq!(receipts_reply.status, 200);
    assert!(receipts_reply.body["total"].as_u64().unwrap_or(0) >= 4);
    let receipts_str = serde_json::to_string(&receipts_reply.body).expect("receipts json");
    assert!(!receipts_str.contains("LEASE_ROTATE_SECRET_A_ORIG"));

    // 6. GC expired leases far in the future and prove persisted VaultReplicationState reloads &
    //    validates cleanly across restart!
    assert_eq!(store.gc_expired_leases(u64::MAX).expect("gc"), 1);
    server.shutdown().await;

    let reloaded = crate::VaultStore::open(&state_dir, &kek_file).expect("reload store after gc");
    assert_eq!(
        reloaded.replication_status().expect("status").last_applied_index,
        store.replication_status().expect("status").last_applied_index
    );
}
