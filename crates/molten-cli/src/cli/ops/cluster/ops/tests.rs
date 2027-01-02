const SECRET_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";
const ISSUER_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const NONCE_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn write_sample_token(path: &std::path::Path) {
    super::admit::issue_join_token(super::args::IssueJoinToken {
        cluster_id: String::from("aspen-prod"),
        token_id: String::from("join-01"),
        role: String::from("learner"),
        expires_at_epoch: 5_000,
        nonce_blake3: String::from(NONCE_REF),
        issuer_ref: String::from(ISSUER_REF),
        cluster_secret_ref: String::from(SECRET_REF),
        target_endpoint: None,
        config_epoch: None,
        wire_domain: None,
        out: Some(path.to_path_buf()),
    })
    .expect("issue sample join token");
}

struct LegacyJoinFixture<'a> {
    state_root: std::path::PathBuf,
    token_file: std::path::PathBuf,
    node_id: &'a str,
    now_epoch: u64,
}

fn legacy_join_input(fixture: LegacyJoinFixture<'_>) -> super::args::Join {
    super::args::Join {
        join_token: None,
        state_root: fixture.state_root,
        token_file: Some(fixture.token_file),
        node_id: String::from(fixture.node_id),
        cluster_id: String::from("aspen-prod"),
        cluster_secret_ref: String::from(SECRET_REF),
        target_endpoint: None,
        config_epoch: None,
        wire_domain: None,
        promote_voter: false,
        now_epoch: Some(fixture.now_epoch),
        json: false,
    }
}

#[test]
fn cluster_join_rejects_mismatched_empty_ledger_and_replays() {
    let dir = tempfile::tempdir().expect("tempdir");
    let token_path = dir.path().join("token.json");
    write_sample_token(&token_path);

    // Empty ledger belonging to a different cluster MUST fail closed.
    let wrong_root = dir.path().join("wrong-cluster");
    std::fs::create_dir_all(&wrong_root).expect("mkdir");
    std::fs::write(wrong_root.join("join-ledger.json"), r#"{"cluster_id":"aspen-other","redemptions":[]}"#)
        .expect("write mismatched empty ledger");
    assert!(
        super::admit::join(legacy_join_input(LegacyJoinFixture {
            state_root: wrong_root,
            token_file: token_path.clone(),
            node_id: "node-2",
            now_epoch: 1_000,
        }))
        .is_err()
    );

    // Valid join succeeds and persists ledger atomically; replay fails closed.
    let good_root = dir.path().join("good-cluster");
    super::admit::join(legacy_join_input(LegacyJoinFixture {
        state_root: good_root.clone(),
        token_file: token_path.clone(),
        node_id: "node-2",
        now_epoch: 1_000,
    }))
    .expect("first join");
    assert!(good_root.join("join-ledger.json").is_file());
    assert!(!good_root.join(".join-ledger.lock").exists());

    assert!(
        super::admit::join(legacy_join_input(LegacyJoinFixture {
            state_root: good_root,
            token_file: token_path,
            node_id: "node-3",
            now_epoch: 1_001,
        }))
        .is_err()
    );
}

#[cfg(unix)]
#[test]
fn cluster_join_rejects_symlink_token_and_symlink_ledger() {
    let dir = tempfile::tempdir().expect("tempdir");
    let real_token = dir.path().join("real-token.json");
    write_sample_token(&real_token);
    let sym_token = dir.path().join("sym-token.json");
    std::os::unix::fs::symlink(&real_token, &sym_token).expect("symlink token");

    let state_root = dir.path().join("state");
    assert!(
        super::admit::join(legacy_join_input(LegacyJoinFixture {
            state_root: state_root.clone(),
            token_file: sym_token,
            node_id: "node-2",
            now_epoch: 1_000,
        }))
        .is_err()
    );

    std::fs::create_dir_all(&state_root).expect("mkdir state");
    let decoy = dir.path().join("decoy.json");
    std::fs::write(&decoy, r#"{"cluster_id":"aspen-prod","redemptions":[]}"#).expect("decoy");
    std::os::unix::fs::symlink(&decoy, state_root.join("join-ledger.json")).expect("symlink ledger");
    assert!(
        super::admit::join(legacy_join_input(LegacyJoinFixture {
            state_root,
            token_file: real_token,
            node_id: "node-2",
            now_epoch: 1_000,
        }))
        .is_err()
    );
}
