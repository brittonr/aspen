//! Positive and planted negative CLI tests for C5 progressive `dev` (`up`/`down`/`deploy`/`build`),
//! bounded `cluster init <topology.ncl>`, durable single-use `cluster join <join-token>`, trust
//! domain isolation, and preserved `molten` compatibility commands.

use molten::delegation::isolation::*;
use molten::delegation::nonce_store::*;

use super::helpers::*;
use crate::cli_cluster::ops::bound_join::*;
use crate::cli_cluster::ops::lifecycle::*;
use crate::cli_cluster::ops::topology::parser::*;
use crate::cli_cluster::ops::topology::*;
use crate::cli_dev::args::*;
use crate::cli_dev::build::*;
use crate::cli_dev::deploy::*;
use crate::cli_dev::lifecycle::*;
use crate::cli_dev::receipts::*;

fn assert_parses(argv: &[&str], check: fn(&crate::cli_root::TopCommand) -> bool) {
    let parsed = crate::cli_root::try_parse_cli(argv.iter().copied()).expect("parse cli").expect("subcommand");
    assert!(check(&parsed), "unexpected parsed command for {argv:?}");
}

// r[verify molten.operator_workflow.dev_cluster_and_embedded_nickel]
// r[verify molten.authority.trust_domain_isolation]
#[test]
fn dev_up_build_deploy_down_emits_ephemeral_receipt_under_two_seconds() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("dev-cluster");
    let bundle = c5_fixture_bundle();

    // `dev build`: verified Mantle bundle readback with zero cross-builds.
    let build = inspect_mantle_bundle(Some(&bundle), None).expect("dev build readback");
    assert_eq!(build.schema, DEV_MANTLE_BUILD_RECEIPT_SCHEMA);
    assert!(!build.cross_build_invoked);
    assert!(build.verified_local_members >= 2);
    assert!(build.stage_receipt_count > 0);

    // Planted negative: non-loopback listener rejected fail-closed by DevEphemeralCa.
    assert!(dev_up_cluster(&c5_dev_up_args(dir.path().join("bad"), 1, "dev-bad", Some("0.0.0.0:9001"))).is_err());

    // `dev up --nodes 3` (<2s) emits `dev-ephemeral-startup-receipt-v1` over DevTrustAnchor.
    let startup = dev_up_cluster(&c5_dev_up_args(root.clone(), 3, "dev-demo", None)).expect("dev up 3 nodes");
    assert_eq!(startup.schema, DEV_EPHEMERAL_RECEIPT_SCHEMA);
    assert_eq!(startup.trust, DEV_RECEIPT_TRUST_LABEL);
    assert_eq!(startup.wire_domain, DEV_TRUST_WIRE_DOMAIN);
    assert_eq!(startup.nodes.len(), 3);
    assert_ne!(startup.state_root_ref, startup.keyring_ref);
    assert!(startup.startup_elapsed_ms < 2_000, "cold dev up exceeded 2s: {}ms", startup.startup_elapsed_ms);
    assert!(root.join(DEV_STARTUP_RECEIPT_FILE).is_file());
    assert!(!root.join("source-gate-trust.json").exists());
    assert_eq!(reconstruct_dev_anchor(&root, &startup).expect("anchor").anchor_ref(), startup.anchor_ref);

    // `dev deploy` stages verified bundle using cluster's DevTrustAnchor wire token.
    let deploy = deploy_bundle_to_dev_cluster(&DevDeploy {
        root: root.clone(),
        bundle,
        actor: Some(String::from("counter-demo")),
        wire_token: None,
        json: false,
    })
    .expect("dev deploy");
    assert_eq!(deploy.schema, DEV_DEPLOY_RECEIPT_SCHEMA);
    assert_eq!(deploy.trust, DEV_RECEIPT_TRUST_LABEL);
    assert_eq!(deploy.target_nodes.len(), 3);

    // `dev down` cleanly removes ephemeral state, keyring, and startup receipt.
    let down = dev_down_cluster(&DevDown {
        root: root.clone(),
        json: false,
    })
    .expect("dev down");
    assert_eq!(down.schema, DEV_SHUTDOWN_RECEIPT_SCHEMA);
    assert_eq!(down.stopped_nodes.len(), 3);
    assert!(!root.join("state").exists());
    assert!(!root.join("keyring").exists());

    // Planted negative: `dev down` refuses a non-dev/production root.
    let prod_root = dir.path().join("prod-root");
    std::fs::create_dir_all(&prod_root).expect("mkdir prod");
    std::fs::write(prod_root.join("source-gate-trust.json"), "{}").expect("write prod marker");
    assert!(
        dev_down_cluster(&DevDown {
            root: prod_root,
            json: false
        })
        .is_err()
    );
}

// r[verify molten.authority.trust_domain_isolation]
#[test]
fn cross_domain_and_cross_cluster_dev_tokens_deny_fail_closed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root_a = dir.path().join("dev-a");
    let root_b = dir.path().join("dev-b");
    let bundle = c5_fixture_bundle();

    let startup_a = dev_up_cluster(&c5_dev_up_args(root_a.clone(), 1, "dev-alpha", None)).expect("dev up alpha");
    let _startup_b = dev_up_cluster(&c5_dev_up_args(root_b.clone(), 1, "dev-beta", None)).expect("dev up beta");
    let dev_a_token = std::fs::read_to_string(root_a.join(DEV_SESSION_TOKEN_REL)).expect("read dev-a token");

    let prod_anchor = ProductionTrustLoader::verify_and_mint(&ProductionAnchorInput {
        cluster_id: "dev-alpha",
        source_binding_ref: C5_REF_A,
        committed_policy_ref: C5_REF_B,
        trust_bundle_ref: C5_REF_C,
        ca_key_ref: C5_REF_D,
        is_signed_source_verified: true,
    })
    .expect("mint prod anchor");
    let cross_domain = admit_production_wire_token(&prod_anchor, dev_a_token.trim(), &TrustAdmissionRequest {
        expected_subject_ref: &startup_a.session_subject_ref,
        required_scope: "dev.cluster.deploy",
        now_secs: 1_700_000_000,
    });
    assert_eq!(
        cross_domain,
        Err(TrustDomainDenial::CrossDomainWireToken {
            expected_domain: PRODUCTION_TRUST_WIRE_DOMAIN,
            actual_domain: DEV_TRUST_WIRE_DOMAIN,
        })
    );

    let prod_token = prod_anchor
        .issue_wire_token(&TrustTokenIssueInput {
            subject_ref: &startup_a.session_subject_ref,
            scope: "dev.cluster.deploy",
            nonce_ref: C5_NONCE_1,
            expires_at_secs: 4_000_000_000,
        })
        .expect("issue prod token");
    let deploy_with = |root, wire| {
        deploy_bundle_to_dev_cluster(&DevDeploy {
            root,
            bundle: bundle.clone(),
            actor: Some(String::from("denied")),
            wire_token: Some(wire),
            json: false,
        })
    };
    assert!(deploy_with(root_a, prod_token).is_err());
    assert!(deploy_with(root_b, dev_a_token).is_err());
}

// r[verify molten.peer_bootstrap.single_step_cluster_join]
#[test]
fn cluster_join_enforces_single_use_concurrency_restart_replay_unsigned_ticket_and_no_voter_promotion() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_root = dir.path().join("cluster-state");
    let wire_token = c5_issue_test_token("join-c5-01", C5_NONCE_1);

    // Unsigned Iroh routing tickets (EndpointTicket & BlobTicket) denied fail-closed.
    for unsigned in [
        "endpointaaaaabbbbbcccccddddd",
        "blobaaaaabbbbbcccccddddd",
        r#"{"EndpointTicket":{"endpoint_addr":"127.0.0.1:9443"}}"#,
        r#"{"BlobTicket":{"blob_format":"raw"}}"#,
    ] {
        assert!(redeem_bound_cluster_join(&c5_join_args(&state_root, unsigned, "node-bad", 1_000, false)).is_err());
    }

    // Voter-promotion attempt refused fail-closed without consuming the nonce.
    assert!(redeem_bound_cluster_join(&c5_join_args(&state_root, &wire_token, "node-4", 1_000, true)).is_err());

    // Positive learner onboarding succeeds once with `is_voter_promotion_admitted == false`.
    let admitted =
        redeem_bound_cluster_join(&c5_join_args(&state_root, &wire_token, "node-4", 1_000, false)).expect("ok");
    assert_eq!(admitted.admitted_role, BootstrapJoinRole::Learner);
    assert!(!admitted.is_voter_promotion_admitted);
    let receipt = std::fs::read_to_string(state_root.join("nodes/node-4/learner-onboarding-receipt.json")).expect("r");
    assert!(receipt.contains(LEARNER_ONBOARDING_RECEIPT_SCHEMA));
    assert!(receipt.contains("\"is_voter_promotion_admitted\": false"));

    // Post-restart replay (fresh DurableNonceStore reopen from disk) denied fail-closed.
    assert!(redeem_bound_cluster_join(&c5_join_args(&state_root, &wire_token, "node-5", 1_001, false)).is_err());

    // Concurrent double-redemption against one DurableNonceStore: strictly 1 ok, 1 err.
    let race_token = c5_issue_test_token("join-c5-race", C5_NONCE_2);
    let dir_root = molten::node_state::DirectoryRoot::open(&state_root).expect("open root");
    let store = std::sync::Arc::new(
        DurableNonceStore::open(&dir_root, &DurableNonceLedgerConfig {
            audience: "aspen-prod",
            target_endpoint: "127.0.0.1:9443",
            wire_domain: PRODUCTION_TRUST_WIRE_DOMAIN,
            cluster_secret_ref: C5_REF_A,
        })
        .expect("open store"),
    );
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let (oks, errs) = std::thread::scope(|scope| {
        let handles: Vec<_> = ["node-r1", "node-r2"]
            .into_iter()
            .map(|node| {
                let (s, b, t) = (std::sync::Arc::clone(&store), std::sync::Arc::clone(&barrier), race_token.clone());
                scope.spawn(move || {
                    b.wait();
                    let req = JoinRedemptionRequest {
                        node_id: node,
                        expected_config_epoch: 3,
                        now_epoch: 1_010,
                    };
                    redeem_bound_join_with_store(&s, &t, &req, false)
                })
            })
            .collect();
        handles.into_iter().fold((0usize, 0usize), |(ok, err), h| {
            if h.join().expect("thread").is_ok() {
                (ok + 1, err)
            } else {
                (ok, err + 1)
            }
        })
    });
    assert_eq!((oks, errs), (1, 1));
}

// r[verify molten.operator_workflow.dev_cluster_and_embedded_nickel]
#[test]
fn cluster_init_topology_positive_and_overbound_or_authority_fabricating_denials() {
    let dir = tempfile::tempdir().expect("tempdir");
    let valid_ncl = dir.path().join("valid.ncl");
    let good_root = dir.path().join("good-state");
    std::fs::write(
        &valid_ncl,
        r#"{ schema = "aspen.cluster-topology.v1", cluster_id = "aspen-prod", config_epoch = 2,
             consensus = { algorithm_profile = "raft", quorum_size = 3 },
             nodes = [{ id = "node-1", role = "seed" }, { id = "node-2", role = "learner" }, { id = "node-3", role = "learner" }] }"#,
    )
    .expect("write valid topology");

    let receipt = init_from_topology(&c5_topo_args(valid_ncl.clone(), good_root.clone(), MAX_CLUSTER_TOPOLOGY_BYTES))
        .expect("cluster init from valid topology");
    assert_eq!(receipt.schema, CLUSTER_TOPOLOGY_RECEIPT_SCHEMA);
    assert_eq!(receipt.initialized_nodes.len(), 3);
    assert!(!receipt.authority_fabricated);
    assert!(!good_root.join("source-gate-trust.json").exists());

    let overbound_root = dir.path().join("overbound-state");
    assert!(init_from_topology(&c5_topo_args(valid_ncl, overbound_root.clone(), 32)).is_err());
    assert!(!overbound_root.exists());

    for (name, body) in [
        (
            "import.ncl",
            r#"{ schema = "aspen.cluster-topology.v1", cluster_id = "c", nodes = import "/etc/passwd" }"#,
        ),
        (
            "fabricate.ncl",
            r#"{ schema = "aspen.cluster-topology.v1", cluster_id = "c", production_trust_anchor = "x", nodes = ["n1"] }"#,
        ),
        (
            "bad-raft.ncl",
            r#"{ schema = "aspen.cluster-topology.v1", cluster_id = "c", consensus = { algorithm_profile = "paxos" }, nodes = ["n1"] }"#,
        ),
    ] {
        let ncl_path = dir.path().join(name);
        let bad_root = dir.path().join(format!("root-{name}"));
        std::fs::write(&ncl_path, body).expect("write negative topology");
        assert!(init_from_topology(&c5_topo_args(ncl_path, bad_root.clone(), MAX_CLUSTER_TOPOLOGY_BYTES)).is_err());
        assert!(!bad_root.exists());
    }
}

// r[verify molten.operator_workflow.consolidated_cli_and_readonly_status]
#[test]
fn preserved_molten_reliability_dogfood_test_and_new_c5_cli_commands_parse() {
    let rel = [
        "molten",
        "reliability",
        "verify-policy-evidence",
        "--policy",
        "p",
        "--environment-declaration",
        "e",
        "--bundle",
        "b",
        "--root",
        "/tmp/r",
    ];
    assert_parses(&rel, |t| matches!(t, crate::cli_root::TopCommand::Reliability { .. }));
    assert_parses(
        &[
            "molten",
            "dogfood",
            "local-node",
            "--state-root",
            "/tmp/s",
            "--out",
            "/tmp/o",
        ],
        |t| matches!(t, crate::cli_root::TopCommand::Dogfood { .. }),
    );
    assert_parses(&["molten", "test", "catalog", "list", "--registry", "/tmp/reg"], |t| {
        matches!(t, crate::cli_root::TopCommand::Test { .. })
    });
    assert_parses(&["molten", "dev", "up", "--nodes", "3", "--root", "/tmp/d"], |t| {
        matches!(t, crate::cli_root::TopCommand::Dev { .. })
    });
    assert_parses(&["molten", "dev", "down", "--root", "/tmp/d"], |t| {
        matches!(t, crate::cli_root::TopCommand::Dev { .. })
    });
    assert_parses(&["molten", "dev", "deploy", "--root", "/tmp/d", "--bundle", "b.json"], |t| {
        matches!(t, crate::cli_root::TopCommand::Dev { .. })
    });
    assert_parses(&["molten", "dev", "build", "--bundle", "b.json"], |t| {
        matches!(t, crate::cli_root::TopCommand::Dev { .. })
    });
    assert_parses(&["molten", "cluster", "init", "topo.ncl", "--state-root", "/tmp/c"], |t| {
        matches!(t, crate::cli_root::TopCommand::Cluster { .. })
    });
    let join = [
        "molten",
        "cluster",
        "join",
        "aspen.join-token.v2:x",
        "--state-root",
        "/tmp/c",
        "--node-id",
        "n4",
        "--audience",
        "aspen-prod",
        "--target-endpoint",
        "127.0.0.1:9443",
        "--config-epoch",
        "1",
        "--cluster-secret-ref",
        C5_REF_A,
    ];
    assert_parses(&join, |t| matches!(t, crate::cli_root::TopCommand::Cluster { .. }));
}
