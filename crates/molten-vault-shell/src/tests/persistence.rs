#[test]
fn secret_store_raft_fencing_audit_journal_and_restart_recovery() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_dir = dir.path().join("state");
    let kek = molten_vault_core::ClusterKek::from_bytes([0x33; 32]);
    let store = crate::SecretStore::open_with_kek(&state_dir, kek.clone()).expect("open store");

    let id = molten_vault_core::SecretId::parse("shared/raft/replicated-key").expect("id");
    let env = store
        .seal_for_put(crate::SealForPutRequest {
            id: &id,
            version: 1,
            plaintext: b"RAFT_SECRET",
            now_ms: 10_000,
        })
        .expect("seal");
    let acl = molten_vault_core::SecretAcl {
        allowed_machines: std::collections::BTreeSet::from([String::from("aspen1")]),
        allowed_units: std::collections::BTreeSet::from([String::from("worker.service")]),
        max_lease_secs: 600,
        allow_offline_cache: false,
    };

    store
        .apply_committed(
            molten_vault_core::RaftLogPosition { log_index: 1, term: 2 },
            molten_vault_core::CatalogLogCommand::PutSecret {
                id: id.clone(),
                envelope: env,
                acl,
                actor: String::from("leader"),
                now_ms: 10_000,
            },
        )
        .expect("apply index 1 term 2");

    // Stale term (1 < 2) and duplicate index (1 <= 1) fail closed.
    assert!(
        store
            .apply_committed(
                molten_vault_core::RaftLogPosition { log_index: 2, term: 1 },
                molten_vault_core::CatalogLogCommand::RevokePrincipal {
                    principal: String::from("aspen1"),
                    grant_id: None,
                    actor: String::from("stale"),
                    reason: String::from("stale term"),
                    now_ms: 11_000,
                },
            )
            .is_err()
    );
    assert_eq!(store.raft_watermark().expect("watermark"), (1, 2));

    // Commit principal revocation at index 2 term 2.
    store
        .apply_committed(
            molten_vault_core::RaftLogPosition { log_index: 2, term: 2 },
            molten_vault_core::CatalogLogCommand::RevokePrincipal {
                principal: String::from("aspen1"),
                grant_id: None,
                actor: String::from("security"),
                reason: String::from("rotated out"),
                now_ms: 12_000,
            },
        )
        .expect("apply revoke");
    assert_eq!(store.raft_watermark().expect("watermark"), (2, 2));

    // Audit journal persisted to vault-audit.jsonl.
    let audit_raw = std::fs::read_to_string(store.audit_log_path()).expect("read vault-audit.jsonl");
    assert!(audit_raw.lines().count() >= 2);
    assert!(!audit_raw.contains("RAFT_SECRET"));

    // Reopen SecretStore from disk -> Raft watermark and revocation survive restart!
    let reopened = crate::SecretStore::open_with_kek(&state_dir, kek).expect("reopen store");
    assert_eq!(reopened.raft_watermark().expect("reopened watermark"), (2, 2));
    assert!(
        reopened
            .authorize_and_open(crate::AuthorizeOpenRequest {
                id: &id,
                machine: "aspen1",
                unit: "worker.service",
                capability_token: None,
                now_ms: 13_000,
            })
            .is_err()
    );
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

    let loaded_mantle = crate::AuthorityPeerMap::load_json_file_with_roots(&etc_mantle_link, &allowed_roots)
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
    let loaded_nix = crate::AuthorityPeerMap::load_json_file_with_roots(&etc_nix_link, &allowed_roots)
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

    // 4. Symlink targeting /tmp/... is REJECTED fail-closed by production
    //    AuthorityPeerMap::load_json_file.
    let tmp_target = canonical_root.join("outside-peer-map.json");
    std::fs::write(&tmp_target, &peer_json).expect("write outside peer-map");
    let tmp_link = etc_dir.join("peer-map-tmp.json");
    std::os::unix::fs::symlink(&tmp_target, &tmp_link).expect("symlink etc->tmp");
    let tmp_err = crate::AuthorityPeerMap::load_json_file(&tmp_link)
        .expect_err("symlink targeting /tmp/... must be rejected fail-closed");
    assert!(tmp_err.contains("must reside inside /mantle/store or /nix/store"), "unexpected error: {tmp_err}");

    // 5. Symlink targeting /mantle/store/../etc/shadow is REJECTED fail-closed.
    let traversal_link = etc_dir.join("peer-map-traversal.json");
    std::os::unix::fs::symlink("/mantle/store/../etc/shadow", &traversal_link).expect("symlink traversal");
    let traversal_err = crate::AuthorityPeerMap::load_json_file(&traversal_link)
        .expect_err("symlink targeting /mantle/store/../etc/shadow must be rejected fail-closed");
    assert!(traversal_err.contains("path traversal"), "unexpected error: {traversal_err}");

    // 6. Direct path containing traversal or NUL/control bytes is REJECTED fail-closed.
    let direct_traversal = crate::AuthorityPeerMap::load_json_file(std::path::Path::new("/mantle/store/../etc/shadow"))
        .expect_err("direct traversal path must be rejected fail-closed");
    assert!(direct_traversal.contains("path traversal"), "unexpected error: {direct_traversal}");

    let control_err = crate::AuthorityPeerMap::load_json_file(std::path::Path::new("/mantle/store/bad\npath"))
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
        let state_err = crate::SecretStore::open_with_kek(path, kek.clone())
            .expect_err("state_dir inside immutable store must fail closed");
        assert!(state_err.contains("immutable store"), "unexpected state_dir error: {state_err}");

        let kek_err = crate::load_kek_file(path).expect_err("kek_file inside immutable store must fail closed");
        assert!(kek_err.contains("immutable store"), "unexpected kek_file error: {kek_err}");

        let share_err =
            crate::load_kek_share_file(path).expect_err("kek_share inside immutable store must fail closed");
        assert!(share_err.contains("immutable store"), "unexpected kek_share error: {share_err}");

        let out_err = crate::write_kek_shares_dir(
            &kek,
            molten_vault_core::SplitScheme {
                threshold_k: 2,
                total_n: 3,
            },
            path,
        )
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
            crate::SecretStore::open_with_kek(&link_dir, kek.clone()).expect_err("symlink state_dir must fail closed");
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
