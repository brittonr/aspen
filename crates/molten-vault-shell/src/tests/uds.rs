use std::os::unix::fs::PermissionsExt;

use base64::Engine;

fn seed_unix_test_secret(store: &crate::SecretStore) {
    let id = molten_vault_core::SecretId::parse("shared/unix/peercred-secret").expect("secret id");
    let env = store
        .seal_for_put(crate::SealForPutRequest {
            id: &id,
            version: 1,
            plaintext: b"KERNEL_VERIFIED_SECRET",
            now_ms: 1_000,
        })
        .expect("seal");
    let acl = molten_vault_core::SecretAcl {
        allowed_machines: std::collections::BTreeSet::from([String::from("aspen1")]),
        allowed_units: std::collections::BTreeSet::from([String::from("aspen-agent.service")]),
        max_lease_secs: 600,
        allow_offline_cache: false,
    };
    let notification = store
        .put_or_rotate(molten_vault_core::PutSecretInput {
            id,
            envelope: env,
            acl,
            actor: "ops",
            now_ms: 1_000,
        })
        .expect("put secret");
    assert_eq!(notification.version, 1);
    assert!(!notification.ciphertext_blake3.is_empty());
}

async fn assert_symlink_and_denied_uid_fail_closed(
    dir: &std::path::Path,
    real_parent: &std::path::Path,
    service: &crate::SecretAuthorityService,
) {
    let link_parent = dir.join("link-parent");
    std::os::unix::fs::symlink(real_parent, &link_parent).expect("symlink parent");
    assert!(
        crate::AuthorityUnixServer::bind(
            link_parent.join("vault.sock"),
            std::sync::Arc::new(crate::PeerCredentialPolicy::new()),
            service.clone(),
        )
        .await
        .is_err()
    );

    let sock_denied = real_parent.join("vault-denied.sock");
    let denied_server = crate::AuthorityUnixServer::bind(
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
}

async fn assert_unix_admin_routes_forbidden(sock_allowed: &std::path::Path) {
    let put_denied = crate::send_unix_http_request(
        sock_allowed,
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
    assert_eq!(
        (put_denied.status, put_denied.body["error"]["code"].as_str()),
        (403, Some("vault_unix_route_forbidden"))
    );

    let restore_denied = crate::send_unix_http_request(
        sock_allowed,
        hyper::Method::POST,
        "/v1/secrets/restore-machine",
        Some(&serde_json::json!({ "machine": "aspen2" })),
    )
    .await
    .expect("unix restore denied");
    assert_eq!(
        (restore_denied.status, restore_denied.body["error"]["code"].as_str()),
        (403, Some("vault_unix_route_forbidden"))
    );

    let list_denied = crate::send_unix_http_request(sock_allowed, hyper::Method::GET, "/v1/secrets/list", None)
        .await
        .expect("unix list denied");
    assert_eq!(
        (list_denied.status, list_denied.body["error"]["code"].as_str()),
        (403, Some("vault_unix_route_forbidden"))
    );
}

#[tokio::test]
async fn unix_socket_so_peercred_enforces_uid_allowlist_mode_0660_and_symlink_safety() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_dir = dir.path().join("state");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x5a; 32]);
    let store = std::sync::Arc::new(crate::SecretStore::open_with_kek(&state_dir, kek).expect("open store"));
    let service = crate::SecretAuthorityService::new(std::sync::Arc::clone(&store));
    seed_unix_test_secret(&store);

    let real_parent = dir.path().join("real-parent");
    std::fs::create_dir(&real_parent).expect("mkdir real parent");
    assert_symlink_and_denied_uid_fail_closed(dir.path(), &real_parent, &service).await;

    let (pair_a, _pair_b) = tokio::net::UnixStream::pair().expect("unix socketpair");
    let our_uid = pair_a.peer_cred().expect("peer_cred").uid();
    let mut allowlist = crate::PeerCredentialPolicy::new();
    allowlist.allow_uid(our_uid, "aspen1").expect("allow current uid");

    let sock_allowed = real_parent.join("vault-allowed.sock");
    let allowed_server =
        crate::AuthorityUnixServer::bind(sock_allowed.clone(), std::sync::Arc::new(allowlist), service)
            .await
            .expect("bind allowed unix server");

    let ok_reply = crate::send_unix_http_request(
        &sock_allowed,
        hyper::Method::POST,
        "/v1/secrets/fetch",
        Some(&serde_json::json!({ "id": "shared/unix/peercred-secret", "unit": "aspen-agent.service" })),
    )
    .await
    .expect("unix allowed fetch");
    assert_eq!(ok_reply.status, 200);
    assert_eq!(super::decode_b64(&ok_reply.body, "plaintext_b64"), b"KERNEL_VERIFIED_SECRET");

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
    assert_eq!(
        (spoof_reply.status, spoof_reply.body["error"]["code"].as_str()),
        (403, Some("secret_machine_spoof"))
    );

    let health_reply = crate::send_unix_http_request(&sock_allowed, hyper::Method::GET, "/v1/secrets/health", None)
        .await
        .expect("unix health");
    assert_eq!(health_reply.status, 200);
    assert_unix_admin_routes_forbidden(&sock_allowed).await;
    allowed_server.shutdown().await;
}
