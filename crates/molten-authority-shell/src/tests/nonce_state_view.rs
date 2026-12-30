use super::*;

struct TempRoot {
    path: std::path::PathBuf,
}

impl TempRoot {
    fn create(label: &str) -> Self {
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("molten-authority-shell-{label}-{pid}"));
        if path.exists() {
            std::fs::remove_dir_all(&path).expect("remove stale temp root");
        }
        std::fs::create_dir_all(&path).expect("create temp root");
        Self { path }
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(0o755));
        }
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

// r[verify molten.operator_workflow.consolidated_cli_and_readonly_status]
#[test]
fn node_state_view_reads_readonly_state_root_with_zero_writes() {
    let temp = TempRoot::create("readonly-view");
    let root = molten_node_host::node_state::DirectoryRoot::open(&temp.path).expect("open root");
    let receipts = root.receipts().expect("receipts ns");
    let startup_path = molten_node_host::node_state::RelativePath::parse("startup.preserves").expect("rel path");
    receipts.write(&startup_path, b"startup-ok").expect("write startup");

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&temp.path, std::fs::Permissions::from_mode(0o555)).expect("chmod 0555");
    }

    let view = NodeStateView::open_existing(&temp.path).expect("open read-only view");
    let summary = view.inspect_summary().expect("inspect readonly summary");
    assert!(summary.has_startup_receipt);
    assert!(!summary.has_shutdown_receipt);
    assert_eq!(summary.present_namespaces, vec![molten_node_host::node_state::NamespaceKind::Receipts]);
    assert_eq!(summary.namespace_entry_counts.get("receipts"), Some(&1));

    let read_ns = view
        .inspect_namespace(molten_node_host::node_state::NamespaceKind::Receipts)
        .expect("inspect receipts")
        .expect("receipts present");
    assert_eq!(read_ns.read_to_string_bounded(&startup_path, 128).expect("read startup"), "startup-ok");
    assert!(
        view.inspect_namespace(molten_node_host::node_state::NamespaceKind::Ledger)
            .expect("missing ledger")
            .is_none()
    );
}

// r[verify molten.peer_bootstrap.single_step_cluster_join]
#[test]
fn durable_nonce_store_blocks_concurrent_double_redemption_and_post_restart_replay() {
    let temp = TempRoot::create("nonce-store");
    let root = molten_node_host::node_state::DirectoryRoot::open(&temp.path).expect("open root");
    let secret = ref_for("cluster-secret");
    let issuer = ref_for("cluster-issuer");
    let config = molten_capability_authority_core::onboarding::DurableNonceLedgerConfig {
        audience: "aspen-prod",
        target_endpoint: "10.0.0.1:7443",
        wire_domain: "aspen.trust.production.v1",
        cluster_secret_ref: &secret,
    };

    let store = std::sync::Arc::new(DurableNonceStore::open(&root, &config).expect("open store"));
    let race_token = molten_capability_authority_core::onboarding::JoinToken::issue(
        &molten_capability_authority_core::onboarding::BoundJoinTokenIssueInput {
            token_id: "tok-race-1",
            audience: "aspen-prod",
            target_endpoint: "10.0.0.1:7443",
            role: molten_capability_authority_core::onboarding::BootstrapJoinRole::Learner,
            config_epoch: 5,
            expires_at_epoch: 500,
            nonce_blake3: &ref_for("nonce-race-1"),
            issuer_ref: &issuer,
            wire_domain: "aspen.trust.production.v1",
            cluster_secret_ref: &secret,
        },
    )
    .expect("issue race token");
    let wire = std::sync::Arc::new(race_token.encode_wire());

    const RACE_WORKERS: usize = 4;
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(RACE_WORKERS));
    let mut handles = Vec::with_capacity(RACE_WORKERS);
    for idx in 0..4_u32 {
        let store_ref = std::sync::Arc::clone(&store);
        let wire_ref = std::sync::Arc::clone(&wire);
        let gate = std::sync::Arc::clone(&barrier);
        handles.push(std::thread::spawn(move || {
            let node_id = format!("node-race-{idx}");
            let request = molten_capability_authority_core::onboarding::JoinRedemptionRequest {
                node_id: &node_id,
                expected_config_epoch: 5,
                now_epoch: 100,
            };
            gate.wait();
            store_ref.redeem_wire_token(&wire_ref, &request, 101)
        }));
    }

    let mut successes = 0_u32;
    let mut replay_denials = 0_u32;
    for handle in handles {
        match handle.join().expect("join thread") {
            Ok(receipt) => {
                assert!(!receipt.is_voter_promotion_admitted);
                assert_eq!(
                    receipt.admitted_role,
                    molten_capability_authority_core::onboarding::BootstrapJoinRole::Learner
                );
                successes += 1;
            }
            Err(NonceStoreError::JoinDenied(
                molten_capability_authority_core::onboarding::JoinTokenDenial::NonceReplay
                | molten_capability_authority_core::onboarding::JoinTokenDenial::NonceAlreadyReserved
                | molten_capability_authority_core::onboarding::JoinTokenDenial::TokenIdReplay,
            )) => {
                replay_denials += 1;
            }
            Err(other) => panic!("unexpected concurrent redemption outcome: {other}"),
        }
    }
    assert_eq!(successes, 1);
    assert_eq!(replay_denials, 3);

    // Reserve a second token without committing (simulating crash after durable reservation).
    let crash_token = molten_capability_authority_core::onboarding::JoinToken::issue(
        &molten_capability_authority_core::onboarding::BoundJoinTokenIssueInput {
            token_id: "tok-crash-2",
            audience: "aspen-prod",
            target_endpoint: "10.0.0.1:7443",
            role: molten_capability_authority_core::onboarding::BootstrapJoinRole::Witness,
            config_epoch: 5,
            expires_at_epoch: 500,
            nonce_blake3: &ref_for("nonce-crash-2"),
            issuer_ref: &issuer,
            wire_domain: "aspen.trust.production.v1",
            cluster_secret_ref: &secret,
        },
    )
    .expect("issue crash token");
    let _reservation = store
        .reserve_nonce(&crash_token, &molten_capability_authority_core::onboarding::JoinRedemptionRequest {
            node_id: "node-crash",
            expected_config_epoch: 5,
            now_epoch: 120,
        })
        .expect("durable reserve before crash");
    drop(store);

    // Reopen fresh DurableNonceStore after simulated restart: BOTH consumed and reserved nonces fail
    // closed!
    let reopened = DurableNonceStore::open(&root, &config).expect("reopen store after restart");
    assert_eq!(reopened.entry_count().expect("count"), 2);
    assert_eq!(
        reopened.nonce_disposition(&race_token.nonce_blake3).expect("disp"),
        Some(molten_capability_authority_core::onboarding::NonceDisposition::Consumed)
    );
    assert_eq!(
        reopened.nonce_disposition(&crash_token.nonce_blake3).expect("disp"),
        Some(molten_capability_authority_core::onboarding::NonceDisposition::Reserved)
    );

    assert!(matches!(
        reopened.redeem_wire_token(
            &wire,
            &molten_capability_authority_core::onboarding::JoinRedemptionRequest {
                node_id: "node-replay-after-restart",
                expected_config_epoch: 5,
                now_epoch: 150,
            },
            151,
        ),
        Err(NonceStoreError::JoinDenied(
            molten_capability_authority_core::onboarding::JoinTokenDenial::NonceReplay
        ))
    ));
    assert!(matches!(
        reopened.reserve_nonce(&crash_token, &molten_capability_authority_core::onboarding::JoinRedemptionRequest {
            node_id: "node-crash-replay",
            expected_config_epoch: 5,
            now_epoch: 150,
        }),
        Err(NonceStoreError::JoinDenied(
            molten_capability_authority_core::onboarding::JoinTokenDenial::NonceAlreadyReserved
        ))
    ));

    assert!(matches!(
        reopened.redeem_wire_token(
            "endpointaaabbbccc111222333",
            &molten_capability_authority_core::onboarding::JoinRedemptionRequest {
                node_id: "node-unsigned",
                expected_config_epoch: 5,
                now_epoch: 150,
            },
            151,
        ),
        Err(NonceStoreError::JoinDenied(
            molten_capability_authority_core::onboarding::JoinTokenDenial::UnsignedRoutingTicketRejected { .. }
        ))
    ));
    assert_eq!(
        race_token.refuse_voter_promotion(),
        molten_capability_authority_core::onboarding::JoinTokenDenial::VoterPromotionForbidden
    );
}
