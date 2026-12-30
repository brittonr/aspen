use super::*;

#[test]
fn continuous_serve_mode_runs_past_max_ticks_and_exits_cleanly_on_shutdown_signal() {
    let (handle, signal) = ShutdownSignal::pair();
    let sink = crate::observability::BufferedTelemetrySink::new(64);
    let controller = ServeLoopController::new(
        ServeLoopConfig {
            mode: ServeLoopMode::Continuous,
            idle_backoff: std::time::Duration::from_millis(5),
            wal_check_enabled: true,
        },
        signal,
        &sink,
    );

    let trigger_handle = handle.clone();
    let summary = controller
        .run(
            || Ok(WalRecoveryStatus::Clean { verified_entries: 4 }),
            |tick| {
                if tick < 15 {
                    Ok(ServeTickOutcome::WorkDone { processed: 2 })
                } else {
                    trigger_handle.trigger();
                    Ok(ServeTickOutcome::Idle)
                }
            },
        )
        .expect("continuous serve run");

    assert_eq!(summary.mode, ServeLoopMode::Continuous);
    assert_eq!(summary.ticks_executed, 15);
    assert_eq!(summary.total_processed, 28);
    assert_eq!(summary.exit_reason, ServeExitReason::ShutdownSignal);
    assert_eq!(summary.wal_status, WalRecoveryStatus::Clean { verified_entries: 4 });
    assert!(sink.snapshot().iter().any(|line| line.contains("\"event\":\"serve_exited\"")));
}

#[test]
fn max_ticks_mode_is_bounded_and_corrupted_wal_fails_closed() {
    let (_handle, signal) = ShutdownSignal::pair();
    let sink = crate::observability::BufferedTelemetrySink::new(32);

    // MaxTicks(0) rejected fail-closed.
    let zero_ctrl = ServeLoopController::new(
        ServeLoopConfig {
            mode: ServeLoopMode::MaxTicks(0),
            idle_backoff: std::time::Duration::from_millis(1),
            wal_check_enabled: false,
        },
        signal.clone(),
        &sink,
    );
    assert!(
        zero_ctrl
            .run(|| Ok(WalRecoveryStatus::Clean { verified_entries: 0 }), |_| Ok(ServeTickOutcome::Idle))
            .is_err()
    );

    // Corrupted WAL blocks startup fail-closed.
    let corrupt_ctrl = ServeLoopController::new(
        ServeLoopConfig {
            mode: ServeLoopMode::Continuous,
            idle_backoff: std::time::Duration::from_millis(1),
            wal_check_enabled: true,
        },
        signal.clone(),
        &sink,
    );
    assert!(
        corrupt_ctrl
            .run(
                || Ok(WalRecoveryStatus::Corrupted {
                    detail: String::from("checksum mismatch"),
                }),
                |_| Ok(ServeTickOutcome::Idle),
            )
            .is_err()
    );
    assert!(sink.snapshot().iter().any(|line| line.contains("\"event\":\"wal_corrupted\"")));

    // MaxTicks(3) runs exactly 3 ticks.
    let bounded_ctrl = ServeLoopController::new(
        ServeLoopConfig {
            mode: ServeLoopMode::MaxTicks(3),
            idle_backoff: std::time::Duration::from_millis(1),
            wal_check_enabled: false,
        },
        signal,
        &sink,
    );
    let summary = bounded_ctrl
        .run(
            || Ok(WalRecoveryStatus::Clean { verified_entries: 0 }),
            |_| Ok(ServeTickOutcome::WorkDone { processed: 1 }),
        )
        .expect("bounded serve");
    assert_eq!(summary.ticks_executed, 3);
    assert_eq!(summary.total_processed, 3);
    assert_eq!(summary.exit_reason, ServeExitReason::MaxTicksReached);
}

#[test]
fn verify_state_root_wal_detects_clean_recovered_and_corrupted_logs() {
    let dir = cap_tempfile::tempdir(cap_tempfile::ambient_authority()).expect("tempdir");
    let root = crate::node_state::DirectoryRoot::from_dir(dir.try_clone().expect("clone dir"));
    root.create_layout().expect("layout");

    // Absent WAL -> Clean(0).
    assert_eq!(verify_state_root_wal(&root).expect("absent wal"), WalRecoveryStatus::Clean { verified_entries: 0 });

    // Well-formed WAL -> Clean(2).
    let wal = crate::node_state::RelativePath::parse("wal/journal.log").expect("rel path");
    root.write(&wal, b"{\"seq\":1}\n{\"seq\":2}\n").expect("write clean wal");
    assert_eq!(verify_state_root_wal(&root).expect("clean wal"), WalRecoveryStatus::Clean { verified_entries: 2 });

    // Partial trailing frame -> Recovered.
    root.write(&wal, b"{\"seq\":1}\n{\"seq\":2").expect("write partial wal");
    assert_eq!(verify_state_root_wal(&root).expect("partial wal"), WalRecoveryStatus::Recovered {
        replayed_entries: 1,
        truncated_tail_bytes: 8,
    });

    // NUL byte corruption -> Corrupted.
    root.write(&wal, b"{\"seq\":1}\n\0bad\n").expect("write corrupt wal");
    assert!(matches!(verify_state_root_wal(&root).expect("corrupt wal"), WalRecoveryStatus::Corrupted { .. }));
}

#[test]
fn serve_loop_drives_periodic_2s_compute_offer_publisher() {
    let (_handle, signal) = ShutdownSignal::pair();
    let sink = crate::observability::BufferedTelemetrySink::new(64);
    let controller = ServeLoopController::new(
        ServeLoopConfig {
            mode: ServeLoopMode::MaxTicks(5),
            idle_backoff: std::time::Duration::from_millis(1),
            wal_check_enabled: false,
        },
        signal,
        &sink,
    );
    let mut agent = crate::compute_agent::ComputeAgent::new(crate::compute_agent::ComputeAgentConfig::new("aspen1"))
        .expect("agent");
    let mut next_rev = 0_u64;
    let summary = controller
        .run_with_compute_agent(
            || Ok(WalRecoveryStatus::Clean { verified_entries: 0 }),
            &mut agent,
            |tick| tick * 1_000,
            |now_secs| {
                next_rev += 1;
                Ok(molten_core::compute_capacity::Offer {
                    schema: String::from(molten_core::compute_capacity::OFFER_SCHEMA),
                    host_id: String::from("aspen1"),
                    host_incarnation: String::from("inc-1"),
                    device_incarnation: String::from("dev-1"),
                    provider_profile_ref: String::from(
                        "blake3:0000000000000000000000000000000000000000000000000000000000000001",
                    ),
                    source_profile_ref: String::from(
                        "blake3:0000000000000000000000000000000000000000000000000000000000000002",
                    ),
                    revision: next_rev,
                    topology_generation: 1,
                    observed_at: now_secs,
                    observation_charge_cursor: None,
                    expires_at: now_secs + 10,
                    health: molten_core::compute_capacity::Health::Healthy,
                    label_authority: molten_core::fabric_membership::LabelAuthority::Measured,
                    compatibility: molten_core::compute_capacity::Compatibility {
                        backend: Some(String::from("rocm-vulkan")),
                        runtime: Some(String::from("linux-native")),
                        architecture: Some(String::from("x86_64-linux")),
                        topology: Some(String::from("strix-halo-unified")),
                        qualification_refs: vec![String::from(
                            "blake3:0000000000000000000000000000000000000000000000000000000000000003",
                        )],
                    },
                    pools: vec![molten_core::compute_capacity::Pool {
                        id: String::from("pool:host-ram"),
                        kind: molten_core::compute_capacity::PoolKind::UnifiedMemoryBytes,
                        authority_id: String::from("authority:aspen1"),
                        total: 128 * 1024 * 1024 * 1024,
                        allocatable: 96 * 1024 * 1024 * 1024,
                        observed_used: Some(16 * 1024 * 1024 * 1024),
                        observed_free: Some(112 * 1024 * 1024 * 1024),
                        is_observation_debited: false,
                    }],
                    views: vec![molten_core::compute_capacity::View {
                        id: String::from("view:host-cpu-ram"),
                        device_id: String::from("host:aspen1"),
                        partition_id: None,
                        granularity: molten_core::compute_capacity::Granularity::Partition,
                        backing_pools: vec![String::from("pool:host-ram")],
                        is_grouping_enforced: true,
                    }],
                })
            },
            |_| Ok(ServeTickOutcome::WorkDone { processed: 1 }),
        )
        .expect("serve loop with compute");
    assert_eq!(summary.ticks_executed, 5);
    // Ticks at 1000ms, 3000ms, 5000ms publish (3 offers on 2s cadence).
    assert_eq!(agent.metrics().offers_published_total, 3);
    assert_eq!(agent.metrics().last_offer_revision, 3);
}
