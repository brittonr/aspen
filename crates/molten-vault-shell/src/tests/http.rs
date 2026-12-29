use base64::Engine;

use super::decode_b64;
use super::scan_dir_for_substring;
use super::spawn_http_vault;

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
    let live_now_ms = <crate::SystemVaultClock as crate::VaultClock>::now_ms(&crate::SystemVaultClock);
    let token =
        molten_vault_core::issue_capability_token(store.capability_key(), &molten_vault_core::CapabilityClaims {
            token_id: String::from("cap-live-1"),
            machine: String::from("aspen1"),
            unit: String::from("redis.service"),
            secret_id: secret_id.clone(),
            expires_ms: live_now_ms.saturating_add(60_000),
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

    // Live default SystemVaultClock MUST deny expired capability tokens fail-closed!
    let expired_token =
        molten_vault_core::issue_capability_token(store.capability_key(), &molten_vault_core::CapabilityClaims {
            token_id: String::from("cap-expired-1"),
            machine: String::from("aspen1"),
            unit: String::from("redis.service"),
            secret_id,
            expires_ms: 1_000_000,
        })
        .expect("issue expired cap");
    let expired_cap = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/redis/auth",
                "unit": "redis.service",
                "machine": "aspen1",
                "capability_token": expired_token
            }),
        )
        .await
        .expect("expired cap fetch");
    assert_eq!(expired_cap.status, 403);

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
async fn http_expired_capability_token_denied_fail_closed_with_injected_clock() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_dir = dir.path().join("state");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x5c; 32]);
    let store = std::sync::Arc::new(crate::VaultStore::open_with_kek(&state_dir, kek).expect("store"));
    let clock = std::sync::Arc::new(crate::MonotonicVaultClock::new(10_000));
    let service = crate::VaultAuthorityService::new(std::sync::Arc::clone(&store)).with_clock(clock);

    let bind_addr: std::net::SocketAddr = "127.0.0.1:0".parse().expect("loopback");
    let server = crate::VaultHttpServer::bind(bind_addr, service).await.expect("bind");
    let client = crate::VaultHttpClient::new(&format!("http://{}", server.local_addr())).expect("client");

    // Request 1 advances clock from 10_000 -> 10_001.
    let put = client
        .post_json(
            "/v1/secrets/put",
            &serde_json::json!({
                "id": "shared/clock/token",
                "plaintext_b64": base64::engine::general_purpose::STANDARD.encode(b"clock-secret"),
                "acl": {
                    "allowed_machines": ["aspen1"],
                    "allowed_units": ["clock.service"],
                    "max_lease_secs": 300,
                    "allow_offline_cache": false
                }
            }),
        )
        .await
        .expect("put");
    assert_eq!(put.status, 200);

    let secret_id = molten_vault_core::SecretId::parse("shared/clock/token").expect("id");
    // Request 2 sees now_ms = 10_001; expires_ms = 10_002 is strictly in the future -> allowed.
    let fresh_token =
        molten_vault_core::issue_capability_token(store.capability_key(), &molten_vault_core::CapabilityClaims {
            token_id: String::from("cap-boundary-fresh"),
            machine: String::from("aspen1"),
            unit: String::from("clock.service"),
            secret_id: secret_id.clone(),
            expires_ms: 10_002,
        })
        .expect("issue fresh cap");
    let fresh_resp = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/clock/token",
                "unit": "clock.service",
                "machine": "aspen1",
                "capability_token": fresh_token
            }),
        )
        .await
        .expect("fresh fetch");
    assert_eq!(fresh_resp.status, 200);

    // Request 3 sees now_ms = 10_002 >= expires_ms (10_002) -> MUST deny fail-closed!
    let at_boundary_token =
        molten_vault_core::issue_capability_token(store.capability_key(), &molten_vault_core::CapabilityClaims {
            token_id: String::from("cap-boundary-expired"),
            machine: String::from("aspen1"),
            unit: String::from("clock.service"),
            secret_id,
            expires_ms: 10_002,
        })
        .expect("issue boundary expired cap");
    let expired_resp = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/clock/token",
                "unit": "clock.service",
                "machine": "aspen1",
                "capability_token": at_boundary_token
            }),
        )
        .await
        .expect("boundary expired fetch");
    assert_eq!(expired_resp.status, 403);

    server.shutdown().await;
}
