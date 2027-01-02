use molten::delegation::isolation::*;
use molten::delegation::nonce_store::*;

use super::super::helpers::*;
use crate::cli_cluster::ops::enroll::*;
use crate::cli_cluster::ops::graph::syntax::*;
use crate::cli_cluster::ops::graph::*;
use crate::cli_cluster::ops::lifecycle::*;

fn assert_concurrent_double_redemption_admits_exactly_once(state_root: &std::path::Path, race_token: &str) {
    assert!(!race_token.is_empty());
    let dir_root = molten::node_state::DirectoryRoot::open(state_root).expect("open root");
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
                let (s, b, t) = (std::sync::Arc::clone(&store), std::sync::Arc::clone(&barrier), race_token.to_owned());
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

// r[verify molten.peer_bootstrap.single_step_cluster_join]
#[test]
fn cluster_join_enforces_single_use_concurrency_restart_replay_unsigned_ticket_and_no_voter_promotion() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_root = dir.path().join("cluster-state");
    let wire_token = c5_issue_test_token("join-c5-01", NonceRef(C5_NONCE_1));

    // Unsigned Iroh routing tickets (EndpointTicket & BlobTicket) denied fail-closed.
    for unsigned in [
        "endpointaaaaabbbbbcccccddddd",
        "blobaaaaabbbbbcccccddddd",
        r#"{"EndpointTicket":{"endpoint_addr":"127.0.0.1:9443"}}"#,
        r#"{"BlobTicket":{"blob_format":"raw"}}"#,
    ] {
        assert!(
            redeem_bound_cluster_join(&c5_join_args(&state_root, RawToken(unsigned), "node-bad", 1_000, false))
                .is_err()
        );
    }

    // Voter-promotion attempt refused fail-closed without consuming the nonce.
    assert!(
        redeem_bound_cluster_join(&c5_join_args(&state_root, RawToken(&wire_token), "node-4", 1_000, true)).is_err()
    );

    // Positive learner onboarding succeeds once with `is_voter_promotion_admitted == false`.
    let admitted = redeem_bound_cluster_join(&c5_join_args(&state_root, RawToken(&wire_token), "node-4", 1_000, false))
        .expect("ok");
    assert_eq!(admitted.admitted_role, BootstrapJoinRole::Learner);
    assert!(!admitted.is_voter_promotion_admitted);
    let receipt = std::fs::read_to_string(state_root.join("nodes/node-4/learner-onboarding-receipt.json")).expect("r");
    assert!(receipt.contains(LEARNER_ONBOARDING_RECEIPT_SCHEMA));
    assert!(receipt.contains("\"is_voter_promotion_admitted\": false"));

    // Post-restart replay (fresh DurableNonceStore reopen from disk) denied fail-closed.
    assert!(
        redeem_bound_cluster_join(&c5_join_args(&state_root, RawToken(&wire_token), "node-5", 1_001, false)).is_err()
    );

    // Concurrent double-redemption against one DurableNonceStore: strictly 1 ok, 1 err.
    let race_token = c5_issue_test_token("join-c5-race", NonceRef(C5_NONCE_2));
    assert_concurrent_double_redemption_admits_exactly_once(&state_root, &race_token);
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

    let receipt = init_from_topology(&c5_topo_args(
        TopologyFile(valid_ncl.clone()),
        good_root.clone(),
        MAX_CLUSTER_TOPOLOGY_BYTES,
    ))
    .expect("cluster init from valid topology");
    assert_eq!(receipt.schema, CLUSTER_TOPOLOGY_RECEIPT_SCHEMA);
    assert_eq!(receipt.initialized_nodes.len(), 3);
    assert!(!receipt.authority_fabricated);
    assert!(!good_root.join("source-gate-trust.json").exists());

    let overbound_root = dir.path().join("overbound-state");
    assert!(init_from_topology(&c5_topo_args(TopologyFile(valid_ncl), overbound_root.clone(), 32)).is_err());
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
        assert!(
            init_from_topology(&c5_topo_args(TopologyFile(ncl_path), bad_root.clone(), MAX_CLUSTER_TOPOLOGY_BYTES))
                .is_err()
        );
        assert!(!bad_root.exists());
    }
}
