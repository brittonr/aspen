//! Operator trust-roots env/file loading, symlink refusal, and path-traversal tests.

fn assert_symlink_and_traversal_roots_rejected(
    workspace: &std::path::Path,
    roots_file: &std::path::Path,
    valid_file: &serde_json::Value,
) {
    assert!(roots_file.is_file());
    let symlink_roots = workspace.join("symlink-trusted-pubkeys.json");
    std::os::unix::fs::symlink(roots_file, &symlink_roots).expect("symlink roots file");
    super::super::crown::load_trusted_ed25519_public_keys_from_file(&symlink_roots)
        .expect_err("symlinked trust-roots file must fail closed");

    let real_sub = workspace.join("real-sub");
    std::fs::create_dir_all(&real_sub).expect("create real sub");
    let real_sub_file = real_sub.join("trusted-source-gate-pubkeys.json");
    std::fs::write(&real_sub_file, serde_json::to_vec(valid_file).expect("serialize")).expect("write");
    let symlink_dir = workspace.join("link-sub");
    std::os::unix::fs::symlink(&real_sub, &symlink_dir).expect("symlink parent dir");
    super::super::crown::load_trusted_ed25519_public_keys_from_file(
        &symlink_dir.join("trusted-source-gate-pubkeys.json"),
    )
    .expect_err("trust-roots file under symlinked parent directory must fail closed");

    let real_grandparent = workspace.join("real-grandparent");
    let real_child = real_grandparent.join("real-child");
    std::fs::create_dir_all(&real_child).expect("create real grandparent/child");
    std::fs::write(
        real_child.join("trusted-source-gate-pubkeys.json"),
        serde_json::to_vec(valid_file).expect("serialize"),
    )
    .expect("write grandparent child roots");
    let link_grandparent = workspace.join("link-grandparent");
    std::os::unix::fs::symlink(&real_grandparent, &link_grandparent).expect("symlink grandparent dir");
    super::super::crown::load_trusted_ed25519_public_keys_from_file(
        &link_grandparent.join("real-child").join("trusted-source-gate-pubkeys.json"),
    )
    .expect_err("trust-roots file under symlinked grandparent directory must fail closed");

    let traversal_path = real_sub.join("../trusted-source-gate-pubkeys.json");
    let curdir_path = workspace.join("./trusted-source-gate-pubkeys.json");
    for bad_path in [
        std::path::PathBuf::from("trusted-source-gate-pubkeys.json"),
        traversal_path,
        curdir_path,
        std::path::PathBuf::from("/etc/molten/bad\0roots.json"),
    ] {
        let err = super::super::crown::load_trusted_ed25519_public_keys_from_file(&bad_path)
            .expect_err(&format!("bad trust-roots path '{}' must fail closed", bad_path.display()));
        assert!(!format!("{err:?}").is_empty());
    }
}

fn assert_malformed_trust_roots_json_rejected(key_a: &str) {
    assert!(!key_a.is_empty());
    let empty_file = serde_json::json!({
        "schema": super::super::crown::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA,
        "ed25519_public_keys": [],
    });
    super::super::crown::parse_trusted_ed25519_public_keys_json(&serde_json::to_vec(&empty_file).expect("serialize"))
        .expect_err("empty trust-roots JSON must fail closed");

    super::super::crown::parse_trusted_ed25519_public_keys_env(&format!("{key_a},{key_a}"))
        .expect_err("duplicate pinned key in env must fail closed");

    let bad_schema = serde_json::json!({
        "schema": "wrong-schema-v0",
        "ed25519_public_keys": [key_a],
    });
    super::super::crown::parse_trusted_ed25519_public_keys_json(&serde_json::to_vec(&bad_schema).expect("serialize"))
        .expect_err("wrong trust-roots schema must fail closed");

    let unknown_field = serde_json::json!({
        "schema": super::super::crown::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA,
        "ed25519_public_keys": [key_a],
        "extra": true,
    });
    let err = super::super::crown::parse_trusted_ed25519_public_keys_json(
        &serde_json::to_vec(&unknown_field).expect("serialize"),
    )
    .expect_err("unknown field in trust-roots JSON must fail closed");
    assert!(!format!("{err:?}").is_empty());
}

#[test]
fn mantle_v2_operator_trust_roots_env_file_symlink_and_traversal_fail_closed() {
    let workspace = crate::test_support::process_workspace("mantle-v2-trust-roots").expect("isolated workspace");
    let key_a = hex::encode(ed25519_dalek::SigningKey::from_bytes(&[0x11; 32]).verifying_key().to_bytes());
    let key_b = hex::encode(ed25519_dalek::SigningKey::from_bytes(&[0x22; 32]).verifying_key().to_bytes());

    let parsed_env = super::super::crown::signers::load_operator_trusted_ed25519_public_keys_from(
        Some(std::ffi::OsString::from(format!("{key_a}, {key_b}"))),
        &workspace.join("nonexistent.json"),
    )
    .expect("valid comma-separated env pubkeys parse");
    assert_eq!(parsed_env, vec![key_a.clone(), key_b]);

    let roots_file = workspace.join("trusted-source-gate-pubkeys.json");
    let valid_file = serde_json::json!({
        "schema": super::super::crown::TRUSTED_SOURCE_GATE_PUBKEYS_SCHEMA,
        "ed25519_public_keys": [key_a],
    });
    std::fs::write(&roots_file, serde_json::to_vec_pretty(&valid_file).expect("serialize roots")).expect("write roots");
    super::super::crown::signers::load_operator_trusted_ed25519_public_keys_from(
        Some(std::ffi::OsString::from("   ")),
        &roots_file,
    )
    .expect_err("empty env var must fail closed without falling back");

    let loaded_file = super::super::crown::signers::load_operator_trusted_ed25519_public_keys_from(None, &roots_file)
        .expect("valid trust-roots file loads");
    assert_eq!(loaded_file, vec![key_a.clone()]);

    assert_symlink_and_traversal_roots_rejected(&workspace, &roots_file, &valid_file);

    super::super::crown::signers::load_operator_trusted_ed25519_public_keys_from(
        None,
        &workspace.join("missing-roots.json"),
    )
    .expect_err("missing trust-roots file must fail closed");

    assert_malformed_trust_roots_json_rejected(&key_a);
}
