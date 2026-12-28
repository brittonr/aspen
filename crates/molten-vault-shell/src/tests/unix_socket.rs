use std::os::unix::fs::PermissionsExt;

use base64::Engine;

use super::decode_b64;

#[tokio::test]
async fn unix_socket_so_peercred_enforces_uid_allowlist_mode_0660_and_symlink_safety() {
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
