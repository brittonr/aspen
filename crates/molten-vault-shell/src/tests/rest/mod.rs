//! HTTP REST vault lifecycle integration tests.

mod caps;

use base64::Engine;

struct FetchSpec<'a> {
    id: &'a str,
    unit: &'a str,
    machine: &'a str,
}

async fn post_fetch(client: &crate::AuthorityHttpClient, spec: FetchSpec<'_>) -> crate::AuthorityClientReply {
    client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({ "id": spec.id, "unit": spec.unit, "machine": spec.machine }),
        )
        .await
        .expect("fetch")
}

async fn assert_rotate_revoke_and_restore(client: &crate::AuthorityHttpClient, secret_v2: &[u8]) {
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

    let fetch_v2 = post_fetch(client, FetchSpec {
        id: "shared/postgres/password",
        unit: "postgres.service",
        machine: "aspen3",
    })
    .await;
    assert_eq!(fetch_v2.status, 200);
    assert_eq!(fetch_v2.body["version"], 2);
    assert_eq!(super::decode_b64(&fetch_v2.body, "plaintext_b64"), secret_v2);

    let revoke = client
        .post_json("/v1/secrets/revoke-machine", &serde_json::json!({ "machine": "aspen2", "reason": "compromised" }))
        .await
        .expect("revoke");
    assert_eq!(revoke.status, 200);

    let revoked_fetch = post_fetch(client, FetchSpec {
        id: "shared/postgres/password",
        unit: "postgres.service",
        machine: "aspen2",
    })
    .await;
    assert_eq!(revoked_fetch.status, 403);
    assert!(revoked_fetch.body.get("plaintext_b64").is_none());

    let restore = client
        .post_json("/v1/secrets/restore-machine", &serde_json::json!({ "machine": "aspen2" }))
        .await
        .expect("restore");
    assert_eq!(restore.status, 200);
    assert_eq!(restore.body["was_revoked"], true);

    let restored_fetch = post_fetch(client, FetchSpec {
        id: "shared/postgres/password",
        unit: "postgres.service",
        machine: "aspen2",
    })
    .await;
    assert_eq!(restored_fetch.status, 200);
    assert_eq!(super::decode_b64(&restored_fetch.body, "plaintext_b64"), secret_v2);
}

async fn assert_audit_events_present(client: &crate::AuthorityHttpClient) {
    let audit = client.get_json("/v1/secrets/audit?limit=100").await.expect("audit");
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
}

#[tokio::test]
async fn http_authority_lifecycle_restart_zero_plaintext_and_audit() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_dir = dir.path().join("state");
    let kek_file = dir.path().join("cluster.kek");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x5c; 32]);
    std::fs::write(&kek_file, format!("{}\n", kek.to_hex())).expect("write kek");

    let secret_v1 = b"ASPEN_ULTRA_SECRET_PG_PASS_V1_998877";
    let secret_v2 = b"ASPEN_ULTRA_SECRET_PG_PASS_V2_665544";
    let (server, client, _store) = super::spawn_http_authority(&state_dir, &kek_file).await;

    let health = client.get_json("/v1/secrets/health").await.expect("health");
    assert_eq!((health.status, health.body["status"].as_str()), (200, Some("ok")));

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
    assert_eq!((put_reply.status, put_reply.body["version"].as_u64()), (200, Some(1)));
    let commit_v1 = put_reply.body["commitment"].as_str().expect("commitment").to_owned();
    assert!(commit_v1.starts_with("blake3:"));

    let fetch_v1 = post_fetch(&client, FetchSpec {
        id: "shared/postgres/password",
        unit: "postgres.service",
        machine: "aspen2",
    })
    .await;
    assert_eq!((fetch_v1.status, fetch_v1.body["version"].as_u64()), (200, Some(1)));
    assert_eq!(fetch_v1.body["commitment"], commit_v1);
    assert_eq!(super::decode_b64(&fetch_v1.body, "plaintext_b64"), secret_v1);
    assert_eq!(fetch_v1.body["reveal_receipt"]["decision"], "pass");

    let bad_unit = post_fetch(&client, FetchSpec {
        id: "shared/postgres/password",
        unit: "nginx.service",
        machine: "aspen2",
    })
    .await;
    assert_eq!(bad_unit.status, 403);
    assert!(bad_unit.body.get("plaintext_b64").is_none());
    let bad_machine = post_fetch(&client, FetchSpec {
        id: "shared/postgres/password",
        unit: "postgres.service",
        machine: "rogue",
    })
    .await;
    assert_eq!(bad_machine.status, 403);
    assert!(bad_machine.body.get("plaintext_b64").is_none());

    assert_rotate_revoke_and_restore(&client, secret_v2).await;

    let list_reply = client.get_json("/v1/secrets/list").await.expect("list");
    assert_eq!(list_reply.status, 200);
    assert!(!list_reply.body.to_string().contains("ASPEN_ULTRA_SECRET"));

    server.shutdown().await;
    assert!(!super::scan_dir_for_substring(&state_dir, secret_v1));
    assert!(!super::scan_dir_for_substring(&state_dir, secret_v2));
    assert!(!super::scan_dir_for_substring(&state_dir, kek.as_bytes()));

    let (server2, client2, _store2) = super::spawn_http_authority(&state_dir, &kek_file).await;
    let reloaded = post_fetch(&client2, FetchSpec {
        id: "shared/postgres/password",
        unit: "postgres.service",
        machine: "aspen2",
    })
    .await;
    assert_eq!((reloaded.status, reloaded.body["version"].as_u64()), (200, Some(2)));
    assert_eq!(super::decode_b64(&reloaded.body, "plaintext_b64"), secret_v2);
    assert_audit_events_present(&client2).await;
    server2.shutdown().await;
}
