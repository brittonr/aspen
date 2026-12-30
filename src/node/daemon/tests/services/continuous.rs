//! Positive and planted negative verification for continuous event-driven daemon mode,
//! shared `iroh::protocol::Router` ALPN admission, low-I/O idle write budgets, and preserved
//! bounded `--max-ticks` serving.

// r[verify molten.node_runtime.event_driven_daemon_and_wal_recovery]

async fn test_dial_endpoint(
    target: &iroh::EndpointAddr,
    alpn: &[u8],
) -> Result<(iroh::Endpoint, iroh::endpoint::Connection), String> {
    let lookup = iroh::address_lookup::memory::MemoryLookup::new();
    lookup.add_endpoint_info(target.clone());
    let client = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .address_lookup(lookup)
        .clear_ip_transports()
        .bind_addr(std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 0)))
        .map_err(|err| format!("client bind addr: {err}"))?
        .bind()
        .await
        .map_err(|err| format!("client bind: {err}"))?;
    let connected = tokio::time::timeout(std::time::Duration::from_secs(3), client.connect(target.clone(), alpn)).await;
    match connected {
        Ok(Ok(conn)) => Ok((client, conn)),
        Ok(Err(err)) => {
            client.close().await;
            Err(format!("connect failed: {err}"))
        }
        Err(_) => {
            client.close().await;
            Err("connect timed out".to_owned())
        }
    }
}

#[tokio::test]
async fn shared_router_admits_enabled_alpns_and_refuses_unenabled_and_unimplemented_alpns() {
    // r[verify molten.node_runtime.event_driven_daemon_and_wal_recovery]
    let root =
        super::super::lifecycle::mailbox::initialized_control_root("node-continuous-router", "node:continuous-router");
    let state_root = crate::node_state::DirectoryRoot::open_existing(&root).expect("state root");

    // Planted negative: requesting an unimplemented protocol fails closed before binding.
    let mut bad_config = super::super::super::listen::router::ContinuousRouterConfig::new();
    bad_config
        .mount_mesh_pool(super::super::super::listen::router::MeshPoolRouterHandler::new(None, None))
        .expect("mount mesh pool");
    bad_config.request_unimplemented_protocol(super::super::super::listen::router::DaemonProtocolKind::Observe);
    let err =
        super::super::super::listen::router::ContinuousDaemonRouter::bind_with_root(&state_root, None, bad_config)
            .await
            .err()
            .expect("unimplemented protocol refused");
    assert!(err.to_string().contains("molten/observe/1"), "{err}");

    // Positive: mount ONLY the 3 implemented C3 protocols (mesh-pool/2, /iroh-bytes/4, suppressed
    // /iroh-gossip/1).
    let wakeup = std::sync::Arc::new(tokio::sync::Notify::new());
    let mesh_handler =
        super::super::super::listen::router::MeshPoolRouterHandler::new(None, Some(std::sync::Arc::clone(&wakeup)));
    let gossip_handler = super::super::super::listen::router::AspenSuppressedGossipHandler::new(
        "node:continuous-router",
        Some(std::sync::Arc::clone(&wakeup)),
    );
    let chunk_root = state_root.chunk_store().expect("chunk store root");
    let blob_store = std::sync::Arc::new(
        crate::blocks::PersistentBlobStore::from_root(chunk_root, 1024 * 1024).expect("persistent blob store"),
    );
    let blob_handler = crate::content_store_adapter::DurableBlobProtocolHandler::new(
        blob_store,
        crate::content_store_adapter::ProviderAccessGate::scoped_hashes(std::collections::BTreeSet::new()),
        crate::content_store_adapter::BulkStreamPathPolicy::AnyAdmittedPath,
    );

    let mut config = super::super::super::listen::router::ContinuousRouterConfig::new();
    config.mount_mesh_pool(mesh_handler.clone()).expect("mount mesh pool");
    config.mount_iroh_bytes(blob_handler).expect("mount iroh bytes");
    config.mount_suppressed_gossip(gossip_handler.clone()).expect("mount suppressed gossip");

    let router = super::super::super::listen::router::ContinuousDaemonRouter::bind_with_root(&state_root, None, config)
        .await
        .expect("bind shared router");
    assert!(router.gossip_plaintext_peer_data_suppressed());
    assert_eq!(gossip_handler.suppression_stats().expect("stats").local_peer_data_bytes_configured, 0);
    assert!(gossip_handler.reject_plaintext_peer_data(b"127.0.0.1:4433").is_err());

    let alpns = router.mounted_alpns();
    assert_eq!(alpns.len(), 3);
    assert!(router.is_protocol_mounted(super::super::super::listen::router::DaemonProtocolKind::MeshPool));
    assert!(router.is_protocol_mounted(super::super::super::listen::router::DaemonProtocolKind::IrohBytes));
    assert!(router.is_protocol_mounted(super::super::super::listen::router::DaemonProtocolKind::IrohGossip));
    assert!(!router.is_protocol_mounted(super::super::super::listen::router::DaemonProtocolKind::FabricWitRpc));
    assert!(!router.is_protocol_mounted(super::super::super::listen::router::DaemonProtocolKind::Observe));

    // Positive: live QUIC dial to enabled molten/mesh-pool/2 succeeds and returns ack.
    let (mesh_client, mesh_conn) =
        test_dial_endpoint(router.endpoint_addr(), super::super::super::listen::router::CONTINUOUS_MESH_POOL_ALPN)
            .await
            .expect("dial enabled mesh-pool ALPN");
    let (mut send, mut recv) = mesh_conn.open_bi().await.expect("open bi");
    send.write_all(b"ping").await.expect("write ping");
    send.finish().expect("finish ping");
    let ack = recv.read_to_end(1024).await.expect("read ack");
    assert_eq!(ack, b"molten-mesh-pool-v2-ack");
    assert_eq!(mesh_handler.accepted_connections(), 1);
    mesh_client.close().await;

    // Positive: live QUIC dial to enabled suppressed /iroh-gossip/1 succeeds.
    let (gossip_client, gossip_conn) =
        test_dial_endpoint(router.endpoint_addr(), super::super::super::listen::router::CONTINUOUS_IROH_GOSSIP_ALPN)
            .await
            .expect("dial enabled gossip ALPN");
    let (mut g_send, mut g_recv) = gossip_conn.open_bi().await.expect("open gossip bi");
    g_send.write_all(b"gossip-ping").await.expect("write gossip ping");
    g_send.finish().expect("finish gossip ping");
    let g_ack = g_recv.read_to_end(1024).await.expect("read gossip ack");
    assert_eq!(g_ack, b"aspen-suppressed-gossip-v1-ack");
    assert_eq!(gossip_handler.accepted_connections(), 1);
    gossip_client.close().await;

    // Planted negative: dialing unenabled/unimplemented ALPNs fails closed at QUIC ALPN negotiation.
    let wit_err =
        test_dial_endpoint(router.endpoint_addr(), super::super::super::listen::router::CONTINUOUS_FABRIC_WIT_RPC_ALPN)
            .await
            .expect_err("unenabled fabric-wit-rpc ALPN must be refused");
    assert!(!wit_err.is_empty());
    let obs_err =
        test_dial_endpoint(router.endpoint_addr(), super::super::super::listen::router::CONTINUOUS_OBSERVE_ALPN)
            .await
            .expect_err("unenabled observe ALPN must be refused");
    assert!(!obs_err.is_empty());

    router.shutdown().await.expect("shutdown shared router");
}

#[test]
fn continuous_daemon_idle_cycles_meet_low_io_write_budget_past_legacy_tick_window() {
    // r[verify molten.node_runtime.event_driven_daemon_and_wal_recovery]
    let root =
        super::super::lifecycle::mailbox::initialized_control_root("node-continuous-idle-io", "node:continuous-idle");
    let state_root = crate::node_state::DirectoryRoot::open_existing(&root).expect("state root");
    let clock = super::super::support::clock::ManualWait::new();

    // Run 600 virtual seconds (120 cycles at 5_000 ms interval — far past bounded tick windows).
    let interval_ms = 5_000_u64;
    let total_virtual_ms = 600_000_u64;
    let stop_root = root.clone();
    clock.at(total_virtual_ms, move || {
        std::fs::write(stop_root.join("stop"), b"").expect("write stop marker");
    });

    // Measure changed/new bytes across every idle sleep after initial service lock creation.
    let started = std::rc::Rc::new(std::cell::Cell::new(false));
    let previous = std::rc::Rc::new(std::cell::RefCell::new(std::collections::BTreeMap::new()));
    let idle_bytes = std::rc::Rc::new(std::cell::Cell::new(0_u64));
    let (h_root, h_started, h_prev, h_bytes) = (root.clone(), started.clone(), previous.clone(), idle_bytes.clone());
    clock.every_sleep(move || {
        let current = super::super::support::snapshots::root_files(&h_root);
        if h_started.get() {
            let delta = super::super::support::snapshots::changed_bytes(&h_prev.borrow(), &current);
            h_bytes.set(h_bytes.get().saturating_add(delta));
        } else {
            h_started.set(true);
        }
        *h_prev.borrow_mut() = current;
    });

    let outcome = super::super::super::service::continuous::serve_continuous_with_wait(
        &state_root,
        &super::super::super::service::continuous::PacedLoopConfig {
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            liveness_interval_ms: interval_ms,
            max_requests_per_tick: 16,
            stop_marker: Some("stop"),
        },
        &clock,
    )
    .expect("continuous idle run");

    assert_eq!(outcome.decision, "pass");
    assert!(outcome.has_stopped);
    assert_eq!(outcome.active_work_turns, 0);
    assert!(outcome.idle_cycles >= 100, "expected >=100 idle cycles, got {}", outcome.idle_cycles);
    let total_virtual_secs = total_virtual_ms / 1_000;
    let bytes_per_sec = idle_bytes.get().checked_div(total_virtual_secs).expect("non-zero virtual duration");
    assert_eq!(idle_bytes.get(), 0, "continuous idle liveness must write zero steady-state bytes");
    assert!(
        bytes_per_sec <= super::super::super::vocabulary::settings::CONTINUOUS_DAEMON_IDLE_WRITE_BUDGET_BYTES_PER_SEC,
        "steady-state write rate {bytes_per_sec} B/s exceeded 0.5 KiB/s budget"
    );
    assert!(!root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE).exists());
}

#[tokio::test]
async fn continuous_live_daemon_processes_work_and_shuts_down_cleanly() {
    // r[verify molten.node_runtime.event_driven_daemon_and_wal_recovery]
    let root =
        super::super::lifecycle::mailbox::initialized_control_root("node-continuous-live", "node:continuous-live");
    let status = super::super::super::lifecycle::running::status_request().expect("status request");
    super::super::super::lifecycle::submission::submit_control_request(
        &super::super::super::vocabulary::requests::ControlSubmitInput {
            state_root: &root,
            request_value: &status.value,
        },
    )
    .expect("submit status");

    let wakeup = std::sync::Arc::new(tokio::sync::Notify::new());
    let mut router_config = super::super::super::listen::router::ContinuousRouterConfig::new();
    router_config
        .mount_mesh_pool(super::super::super::listen::router::MeshPoolRouterHandler::new(
            None,
            Some(std::sync::Arc::clone(&wakeup)),
        ))
        .expect("mount mesh pool");
    router_config
        .mount_suppressed_gossip(super::super::super::listen::router::AspenSuppressedGossipHandler::new(
            "node:continuous-live",
            Some(std::sync::Arc::clone(&wakeup)),
        ))
        .expect("mount suppressed gossip");

    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let outbox_dir = root.join(super::super::super::vocabulary::settings::CONTROL_OUTBOX_DIR);
    tokio::spawn(async move {
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < deadline {
            let is_processed = std::fs::read_dir(&outbox_dir).ok().is_some_and(|entries| {
                entries
                    .flatten()
                    .any(|entry| entry.file_name().to_string_lossy().ends_with(".control-receipt.preserves"))
            });
            if is_processed {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        // Allow at least one paced idle liveness cycle after the active work turn completes.
        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
        shutdown_tx.send(()).expect("continuous daemon still awaiting shutdown signal");
    });

    let outcome = super::super::super::service::continuous::serve_control_live_continuous(
        super::super::super::service::continuous::ContinuousServeInput {
            state_root: &root,
            topic: super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC,
            liveness_interval_ms: 20,
            max_requests_per_tick: 16,
            supervisor_policy_value: None,
            stop_marker: None,
            bind_addr: None,
            router_config,
        },
        wakeup,
        async move {
            shutdown_rx.await.expect("shutdown trigger task sent signal");
        },
    )
    .await
    .expect("serve continuous live");

    assert_eq!(outcome.decision, "pass");
    assert!(outcome.has_stopped);
    assert_eq!(outcome.active_work_turns, 1);
    assert_eq!(outcome.processed_request_refs.len(), 1);
    assert!(outcome.liveness_cycles >= 2);
    assert!(outcome.gossip_plaintext_peer_data_suppressed);
    assert_eq!(outcome.mounted_alpns.len(), 2);
    assert!(!root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE).exists());
}

#[test]
fn bounded_max_ticks_mode_preserves_legacy_tick_and_pacing_contract() {
    // r[verify molten.node_runtime.event_driven_daemon_and_wal_recovery]
    let root =
        super::super::lifecycle::mailbox::initialized_control_root("node-bounded-preserved", "node:bounded-preserved");
    let clock = super::super::support::clock::ManualWait::new();
    let served =
        super::super::support::clock::serve_paced(&super::super::support::clock::serve_input(&root, 3, 1_000), &clock)
            .expect("bounded serve");
    assert_eq!(served.decision, "pass");
    assert_eq!(served.ticks, 3);
    assert_eq!(clock.slept(), 2_000);
    assert_eq!(served.heartbeat_receipt_refs.len(), 3);
    assert!(!served.has_stopped);
}
