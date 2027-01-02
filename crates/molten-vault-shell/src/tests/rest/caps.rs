//! HTTP capability-token, unknown-field rejection, and injected-clock tests.

use base64::Engine;

struct SecretPutSpec<'a> {
    id: &'a str,
    unit: &'a str,
    plaintext: &'a [u8],
}

struct CapFetchSpec<'a> {
    id: &'a str,
    unit: &'a str,
    token: &'a str,
}

async fn put_single_secret(client: &crate::AuthorityHttpClient, spec: SecretPutSpec<'_>) {
    let put = client
        .post_json(
            "/v1/secrets/put",
            &serde_json::json!({
                "id": spec.id,
                "plaintext_b64": base64::engine::general_purpose::STANDARD.encode(spec.plaintext),
                "acl": {
                    "allowed_machines": ["aspen1"],
                    "allowed_units": [spec.unit],
                    "max_lease_secs": 300,
                    "allow_offline_cache": false
                }
            }),
        )
        .await
        .expect("put");
    assert_eq!(put.status, 200);
}

async fn fetch_with_cap(client: &crate::AuthorityHttpClient, spec: CapFetchSpec<'_>) -> crate::AuthorityClientReply {
    client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": spec.id,
                "unit": spec.unit,
                "machine": "aspen1",
                "capability_token": spec.token
            }),
        )
        .await
        .expect("cap fetch")
}

#[tokio::test]
async fn http_capability_token_and_deny_unknown_fields() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_dir = dir.path().join("state");
    let kek_file = dir.path().join("cluster.kek");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x7a; 32]);
    std::fs::write(&kek_file, kek.to_hex()).expect("write kek");

    let (server, client, store) = super::super::spawn_http_authority(&state_dir, &kek_file).await;
    put_single_secret(&client, SecretPutSpec {
        id: "shared/redis/auth",
        unit: "redis.service",
        plaintext: b"redis-pass",
    })
    .await;

    let secret_id = molten_vault_core::SecretId::parse("shared/redis/auth").expect("id");
    let live_now_ms = <crate::SystemAuthorityClock as crate::VaultClock>::now_ms(&crate::SystemAuthorityClock);
    let token =
        molten_vault_core::issue_capability_token(store.capability_key(), &molten_vault_core::CapabilityClaims {
            token_id: String::from("cap-live-1"),
            machine: String::from("aspen1"),
            unit: String::from("redis.service"),
            secret_id: secret_id.clone(),
            expires_ms: live_now_ms.saturating_add(60_000),
        })
        .expect("issue cap");
    let ok_cap = fetch_with_cap(&client, CapFetchSpec {
        id: "shared/redis/auth",
        unit: "redis.service",
        token: &token,
    })
    .await;
    assert_eq!(ok_cap.status, 200);
    assert!(ok_cap.body["reveal_receipt"]["capability_claim_ref"].is_string());

    let expired_token =
        molten_vault_core::issue_capability_token(store.capability_key(), &molten_vault_core::CapabilityClaims {
            token_id: String::from("cap-expired-1"),
            machine: String::from("aspen1"),
            unit: String::from("redis.service"),
            secret_id,
            expires_ms: 1_000_000,
        })
        .expect("issue expired cap");
    assert_eq!(
        fetch_with_cap(&client, CapFetchSpec {
            id: "shared/redis/auth",
            unit: "redis.service",
            token: &expired_token
        })
        .await
        .status,
        403
    );
    assert_eq!(
        fetch_with_cap(&client, CapFetchSpec {
            id: "shared/redis/auth",
            unit: "redis.service",
            token: "aspen.cap.v1.deadbeef.0000000000000000000000000000000000000000000000000000000000000000",
        },)
        .await
        .status,
        403
    );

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
    let store = std::sync::Arc::new(crate::SecretStore::open_with_kek(&state_dir, kek).expect("store"));
    let clock = std::sync::Arc::new(crate::MonotonicAuthorityClock::new(10_000));
    let service = crate::SecretAuthorityService::new(std::sync::Arc::clone(&store)).with_clock(clock);

    let bind_addr: std::net::SocketAddr = "127.0.0.1:0".parse().expect("loopback");
    let server = crate::AuthorityHttpServer::bind(bind_addr, service).await.expect("bind");
    let client = crate::AuthorityHttpClient::new(&format!("http://{}", server.local_addr())).expect("client");

    // Request 1 advances clock from 10_000 -> 10_001.
    put_single_secret(&client, SecretPutSpec {
        id: "shared/clock/token",
        unit: "clock.service",
        plaintext: b"clock-secret",
    })
    .await;

    let secret_id = molten_vault_core::SecretId::parse("shared/clock/token").expect("id");
    let fresh_token =
        molten_vault_core::issue_capability_token(store.capability_key(), &molten_vault_core::CapabilityClaims {
            token_id: String::from("cap-boundary-fresh"),
            machine: String::from("aspen1"),
            unit: String::from("clock.service"),
            secret_id: secret_id.clone(),
            expires_ms: 10_002,
        })
        .expect("issue fresh cap");
    assert_eq!(
        fetch_with_cap(&client, CapFetchSpec {
            id: "shared/clock/token",
            unit: "clock.service",
            token: &fresh_token,
        })
        .await
        .status,
        200
    );

    let at_boundary_token =
        molten_vault_core::issue_capability_token(store.capability_key(), &molten_vault_core::CapabilityClaims {
            token_id: String::from("cap-boundary-expired"),
            machine: String::from("aspen1"),
            unit: String::from("clock.service"),
            secret_id,
            expires_ms: 10_002,
        })
        .expect("issue boundary expired cap");
    assert_eq!(
        fetch_with_cap(&client, CapFetchSpec {
            id: "shared/clock/token",
            unit: "clock.service",
            token: &at_boundary_token,
        })
        .await
        .status,
        403
    );
    server.shutdown().await;
}
