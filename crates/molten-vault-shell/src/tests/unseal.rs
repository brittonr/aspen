use base64::Engine;

const APPROVED_UKI: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const UNAPPROVED_UKI: &str = "2222222222222222222222222222222222222222222222222222222222222222";

fn setup_shares_and_assert_bad_quorums(dir: &std::path::Path, state_dir: &std::path::Path) -> [std::path::PathBuf; 3] {
    let shares_dir = dir.join("kek-shares");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x6d; 32]);
    let summary = crate::write_kek_shares_dir(
        &kek,
        molten_vault_core::SplitScheme {
            threshold_k: 2,
            total_n: 3,
        },
        &shares_dir,
    )
    .expect("write 2-of-3 shares");
    assert_eq!((summary.threshold_k, summary.total_n, summary.share_files.len()), (2, 3, 3));
    assert_eq!(summary.commitment_blake3.len(), 64);

    let paths = [
        shares_dir.join("share-1.json"),
        shares_dir.join("share-2.json"),
        shares_dir.join("share-3.json"),
    ];
    for share_path in &paths {
        assert!(share_path.is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(share_path).expect("metadata").permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "share file must be 0600");
        }
    }
    assert!(crate::SecretStore::open_with_kek_shares(state_dir, std::slice::from_ref(&paths[0])).is_err());

    let tampered_path = dir.join("tampered-share.json");
    let mut tampered_share = crate::load_kek_share_file(&paths[1]).expect("load share 2");
    tampered_share.payload[0] ^= 0x01;
    std::fs::write(&tampered_path, serde_json::to_vec(&tampered_share).expect("json")).expect("write tampered");
    assert!(crate::SecretStore::open_with_kek_shares(state_dir, &[paths[0].clone(), tampered_path]).is_err());
    paths
}

async fn assert_uki_denials_and_audit(client: &crate::AuthorityHttpClient, body_without_uki: &[u8]) {
    let missing = client
        .request_json(hyper::Method::POST, "/v1/secrets/fetch", Some(body_without_uki.to_vec()))
        .await
        .expect("fetch missing uki");
    assert_eq!(
        (missing.status, missing.body["error"]["code"].as_str()),
        (403, Some("secret_uki_attestation_denied"))
    );
    assert!(missing.body.get("plaintext_b64").is_none());

    for header_val in [UNAPPROVED_UKI, "bad-hex"] {
        let resp = client
            .request_json_with_headers(hyper::Method::POST, "/v1/secrets/fetch", Some(body_without_uki.to_vec()), &[(
                "X-Aspen-Measured-Uki",
                header_val,
            )])
            .await
            .expect("fetch bad uki");
        assert_eq!((resp.status, resp.body["error"]["code"].as_str()), (403, Some("secret_uki_attestation_denied")));
        assert!(resp.body.get("plaintext_b64").is_none());
    }

    let conflict_body = serde_json::to_vec(&crate::SecretFetchRequest {
        id: String::from("shared/vault/threshold-test"),
        unit: String::from("aspen-agent.service"),
        machine: Some(String::from("aspen2")),
        capability_token: None,
        measured_uki_blake3: Some(String::from(UNAPPROVED_UKI)),
    })
    .expect("encode conflict");
    let conflict = client
        .request_json_with_headers(hyper::Method::POST, "/v1/secrets/fetch", Some(conflict_body), &[(
            "X-Aspen-Measured-Uki",
            APPROVED_UKI,
        )])
        .await
        .expect("fetch conflict uki");
    assert_eq!(
        (conflict.status, conflict.body["error"]["code"].as_str()),
        (403, Some("secret_uki_attestation_denied"))
    );

    let audit = client.get_json("/v1/secrets/audit?limit=100").await.expect("audit");
    assert_eq!(audit.status, 200);
    let events = audit.body["events"].as_array().expect("events array");
    for reason in [
        "uki_measurement_missing",
        "uki_hash_not_approved",
        "uki_measurement_malformed",
        "uki_measurement_conflict",
    ] {
        assert!(events.iter().any(|ev| {
            ev["action"] == "uki_attestation_denied"
                && ev["outcome"]["status"] == "denied"
                && ev["outcome"]["reason"] == reason
        }));
    }
}

async fn assert_approved_uki_fetches(client: &crate::AuthorityHttpClient, secret_payload: &[u8]) -> Vec<u8> {
    let body_without_uki = serde_json::to_vec(&crate::SecretFetchRequest {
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
            APPROVED_UKI,
        )])
        .await
        .expect("fetch with header uki");
    assert_eq!(ok_header.status, 200);
    assert_eq!(super::decode_b64(&ok_header.body, "plaintext_b64"), secret_payload);

    let ok_body = client
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/vault/threshold-test",
                "unit": "aspen-agent.service",
                "machine": "aspen2",
                "measured_uki_blake3": APPROVED_UKI
            }),
        )
        .await
        .expect("fetch with body uki");
    assert_eq!(ok_body.status, 200);
    assert_eq!(super::decode_b64(&ok_body.body, "plaintext_b64"), secret_payload);
    body_without_uki
}

#[tokio::test]
async fn http_authority_2_of_3_kek_shares_and_uki_attestation_e2e() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_dir = dir.path().join("state");
    let uki_policy_path = dir.path().join("uki-policy.json");
    let [share_1, share_2, share_3] = setup_shares_and_assert_bad_quorums(dir.path(), &state_dir);

    std::fs::write(
        &uki_policy_path,
        serde_json::to_vec_pretty(&serde_json::json!({
            "require_uki_attestation": true,
            "machines": { "aspen2": [APPROVED_UKI] }
        }))
        .expect("uki policy json"),
    )
    .expect("write uki policy");
    let uki_policy = crate::load_uki_policy_file(&uki_policy_path).expect("load uki policy");

    let store = std::sync::Arc::new(
        crate::SecretStore::open_with_kek_shares(&state_dir, &[share_1, share_3.clone()])
            .expect("open store with shares 1+3"),
    );
    let service = crate::SecretAuthorityService::new(store).with_uki_policy(uki_policy.clone());
    let addr: std::net::SocketAddr = "127.0.0.1:0".parse().expect("loopback");
    let server = crate::AuthorityHttpServer::bind(addr, service).await.expect("bind http");
    let client = crate::AuthorityHttpClient::new(&format!("http://{}", server.local_addr())).expect("client");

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

    let body_without_uki = assert_approved_uki_fetches(&client, secret_payload).await;
    assert_uki_denials_and_audit(&client, &body_without_uki).await;
    server.shutdown().await;

    let store2 = std::sync::Arc::new(
        crate::SecretStore::open_with_kek_shares(&state_dir, &[share_2, share_3]).expect("open store with shares 2+3"),
    );
    let server2 =
        crate::AuthorityHttpServer::bind(addr, crate::SecretAuthorityService::new(store2).with_uki_policy(uki_policy))
            .await
            .expect("bind http 2");
    let client2 = crate::AuthorityHttpClient::new(&format!("http://{}", server2.local_addr())).expect("client 2");
    let restarted = client2
        .post_json(
            "/v1/secrets/fetch",
            &serde_json::json!({
                "id": "shared/vault/threshold-test",
                "unit": "aspen-agent.service",
                "machine": "aspen2",
                "measured_uki_blake3": APPROVED_UKI
            }),
        )
        .await
        .expect("fetch after shares 2+3 restart");
    assert_eq!(restarted.status, 200);
    assert_eq!(super::decode_b64(&restarted.body, "plaintext_b64"), secret_payload);
    server2.shutdown().await;
}
