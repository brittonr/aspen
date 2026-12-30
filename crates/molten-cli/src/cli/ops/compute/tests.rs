#[test]
fn compute_offers_and_top_are_strictly_readonly_on_live_host() {
    let dir = tempfile::tempdir().expect("tempdir");
    assert!(std::fs::read_dir(dir.path()).expect("read_dir").next().is_none());

    let probed = super::probe_live_host_readonly(None, None).expect("live probe");
    let json = super::format::render_offers_json(&probed).expect("offers json");
    let parsed: serde_json::Value = serde_json::from_str(&json).expect("parse offers json");
    assert_eq!(parsed["offer"]["schema"], "molten.compute.offer.v1");

    let top_text = super::format::render_compute_top(&probed, false, &[]);
    assert!(top_text.contains("ASPEN COMPUTE TOP"));
    assert!(top_text.len() <= super::format::MAX_COMPUTE_TOP_RENDER_BYTES);

    // Run top command against empty state_root and prove zero mutation.
    super::run_top(&super::input::ComputeTopArgs {
        state_root: Some(dir.path().to_path_buf()),
        host_id: None,
        json: false,
    })
    .expect("run compute top");
    assert!(
        std::fs::read_dir(dir.path()).expect("read_dir after").next().is_none(),
        "molten compute top must never create or mutate files in state_root"
    );
}

#[test]
fn compute_reserve_persists_across_invocations_and_validates_views_and_bounds() {
    let state_dir = tempfile::tempdir().expect("state tempdir");
    let probed = super::probe_live_host_readonly(None, None).expect("live probe");
    let ram_pool = probed.offer.pools.iter().find(|p| p.id == "pool:host-ram").expect("host-ram pool");
    let over_half = (ram_pool.allocatable / 2).saturating_add(1024);

    // First durable reservation claiming >50% of host RAM succeeds and persists to state_root.
    super::claim::run_reserve(&super::input::ComputeReserveArgs {
        view: String::from("view:host-cpu-ram"),
        pools: vec![format!("pool:host-ram={over_half}")],
        consumer: String::from("test-op"),
        operation_id: Some(String::from("op-cli-durable-1")),
        ttl_secs: 60,
        state_root: Some(state_dir.path().to_path_buf()),
        cgroup_root: None,
        host_id: None,
        json: true,
    })
    .expect("first durable host-ram reservation");

    // Strictly read-only top sees the active reservation from state_root.
    let loaded =
        super::book::load_live_reservations_readonly(state_dir.path(), probed.offer.observed_at).expect("load");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].allocation_id, "alloc-op-cli-durable-1");
    let rendered = super::format::render_compute_top(&probed, true, &loaded);
    assert!(rendered.contains("RESERVATIONS      | active=1"));
    assert!(rendered.contains("alloc-op-cli-durable-1"));

    // Second invocation attempting to reserve >50% again MUST fail closed (cross-invocation
    // accounting!).
    let oversub = super::claim::run_reserve(&super::input::ComputeReserveArgs {
        view: String::from("view:host-cpu-ram"),
        pools: vec![format!("pool:host-ram={over_half}")],
        consumer: String::from("test-op-2"),
        operation_id: Some(String::from("op-cli-durable-2")),
        ttl_secs: 60,
        state_root: Some(state_dir.path().to_path_buf()),
        cgroup_root: None,
        host_id: None,
        json: false,
    });
    assert!(oversub.is_err(), "cross-invocation oversubscription must be denied");

    // B1: Duplicate pool claims rejected.
    assert!(
        super::claim::parse_pool_claims(&[String::from("pool:host-ram=1024"), String::from("pool:host-ram=1024")])
            .is_err()
    );

    // B6: Pool not belonging to target view rejected fail-closed.
    let wrong_pool = super::claim::run_reserve(&super::input::ComputeReserveArgs {
        view: String::from("view:host-cpu-ram"),
        pools: vec![String::from("pool:nonexistent-gpu=1")],
        consumer: String::from("test-op"),
        operation_id: Some(String::from("op-wrong-pool")),
        ttl_secs: 30,
        state_root: None,
        cgroup_root: None,
        host_id: None,
        json: false,
    });
    assert!(wrong_pool.is_err());

    // B6: Zero TTL, >86400 TTL, and control-character consumer rejected fail-closed.
    for bad_ttl in [0_u64, super::MAX_RESERVATION_TTL_SECS + 1] {
        let err = super::claim::run_reserve(&super::input::ComputeReserveArgs {
            view: String::from("view:host-cpu-ram"),
            pools: vec![String::from("pool:host-ram=1048576")],
            consumer: String::from("test-op"),
            operation_id: None,
            ttl_secs: bad_ttl,
            state_root: None,
            cgroup_root: None,
            host_id: None,
            json: false,
        });
        assert!(err.is_err());
    }
    assert!(super::input::validate_cli_id("bad\nconsumer", "--consumer").is_err());
    assert!(super::claim::parse_pool_claims(&[String::from("missing_equals")]).is_err());
}

#[test]
fn compute_exec_and_release_lifecycle_enforces_cgroup_env_ttl_and_fails_closed() {
    let state_dir = tempfile::tempdir().expect("state tempdir");
    let cgroup_dir = tempfile::tempdir().expect("cgroup tempdir");

    // 1. Reserve a host-ram lease with cgroup_root; verify cgroup_name is persisted in ledger.
    super::claim::run_reserve(&super::input::ComputeReserveArgs {
        view: String::from("view:host-cpu-ram"),
        pools: vec![format!("pool:host-ram={}", 16 * 1_024 * 1_024)],
        consumer: String::from("exec-tester"),
        operation_id: Some(String::from("op-exec-release-1")),
        ttl_secs: 60,
        state_root: Some(state_dir.path().to_path_buf()),
        cgroup_root: Some(cgroup_dir.path().to_path_buf()),
        host_id: None,
        json: true,
    })
    .expect("reserve lease with cgroup");

    let probed = super::probe_live_host_readonly(None, None).expect("live probe");
    let mut loaded =
        super::book::load_live_reservations_readonly(state_dir.path(), probed.offer.observed_at).expect("load");
    assert_eq!(loaded.len(), 1);
    let cgroup_name = loaded[0].cgroup_name.clone().expect("persisted cgroup_name");
    assert!(cgroup_dir.path().join(&cgroup_name).is_dir());

    // Add a persisted device env var to verify deterministic env injection into child process.
    loaded[0].env_vars.insert(String::from("ROCR_VISIBLE_DEVICES"), String::from("0"));
    super::book::persist_live_reservations(state_dir.path(), loaded).expect("persist env");

    // 2. Positive exec: runs command with injected env, enrolls PID into cgroup.procs, does NOT remove
    //    the lease from the ledger.
    let exec_receipt = super::exec::execute_exec(&super::input::ComputeExecArgs {
        lease: String::from("alloc-op-exec-release-1"),
        state_root: state_dir.path().to_path_buf(),
        cgroup_root: Some(cgroup_dir.path().to_path_buf()),
        host_id: None,
        json: true,
        command: vec![
            String::from("/usr/bin/env"),
            String::from("sh"),
            String::from("-c"),
            String::from("printf '%s' \"$ROCR_VISIBLE_DEVICES\""),
        ],
    })
    .expect("exec under lease");
    assert!(exec_receipt.succeeded);
    assert!(!exec_receipt.timed_out);
    assert_eq!(exec_receipt.exit_code, Some(0));
    assert!(exec_receipt.cgroup_enrolled);
    assert_eq!(exec_receipt.cgroup_name, cgroup_name);
    assert_eq!(exec_receipt.stdout.as_deref(), Some("0"));
    let procs_text = std::fs::read_to_string(cgroup_dir.path().join(&cgroup_name).join("cgroup.procs"))
        .expect("read mock cgroup.procs");
    assert!(procs_text.trim().parse::<u32>().is_ok_and(|pid| pid > 0));
    // Lease MUST remain active until explicit release.
    let still_live =
        super::book::load_live_reservations_readonly(state_dir.path(), probed.offer.observed_at).expect("still live");
    assert_eq!(still_live.len(), 1);

    // 3. Negative exec: non-zero exit code propagates cleanly in receipt and run_exec fails.
    let nonzero_args = super::input::ComputeExecArgs {
        lease: String::from("alloc-op-exec-release-1"),
        state_root: state_dir.path().to_path_buf(),
        cgroup_root: None,
        host_id: None,
        json: true,
        command: vec![
            String::from("/usr/bin/env"),
            String::from("sh"),
            String::from("-c"),
            String::from("exit 7"),
        ],
    };
    let nonzero_receipt = super::exec::execute_exec(&nonzero_args).expect("execute nonzero");
    assert!(!nonzero_receipt.succeeded);
    assert_eq!(nonzero_receipt.exit_code, Some(7));
    assert!(super::exec::run_exec(&nonzero_args).is_err());

    // 4. Negative exec: unknown lease, host mismatch, and symlinked cgroup.procs fail closed.
    assert!(
        super::exec::execute_exec(&super::input::ComputeExecArgs {
            lease: String::from("alloc-nonexistent"),
            state_root: state_dir.path().to_path_buf(),
            cgroup_root: None,
            host_id: None,
            json: true,
            command: vec![String::from("/usr/bin/env"), String::from("true")],
        })
        .is_err()
    );
    assert!(
        super::exec::execute_exec(&super::input::ComputeExecArgs {
            lease: String::from("alloc-op-exec-release-1"),
            state_root: state_dir.path().to_path_buf(),
            cgroup_root: None,
            host_id: Some(String::from("different-host-id")),
            json: true,
            command: vec![String::from("/usr/bin/env"), String::from("true")],
        })
        .is_err()
    );

    #[cfg(unix)]
    {
        // Replace mock cgroup.procs with a symlink -> exec must fail closed BEFORE spawning child.
        let procs_path = cgroup_dir.path().join(&cgroup_name).join("cgroup.procs");
        std::fs::remove_file(&procs_path).expect("remove mock procs");
        let victim = state_dir.path().join("victim.txt");
        std::fs::write(&victim, b"UNTOUCHED").expect("write victim");
        std::os::unix::fs::symlink(&victim, &procs_path).expect("symlink procs");
        let sentinel = state_dir.path().join("should-not-exist");
        let sym_err = super::exec::execute_exec(&super::input::ComputeExecArgs {
            lease: String::from("alloc-op-exec-release-1"),
            state_root: state_dir.path().to_path_buf(),
            cgroup_root: Some(cgroup_dir.path().to_path_buf()),
            host_id: None,
            json: true,
            command: vec![
                String::from("/usr/bin/env"),
                String::from("sh"),
                String::from("-c"),
                format!("echo bad > {}", sentinel.display()),
            ],
        });
        assert!(sym_err.is_err());
        assert!(!sentinel.exists(), "child must never spawn when cgroup leaf fails symlink check");
        assert_eq!(std::fs::read(&victim).expect("read victim"), b"UNTOUCHED");
        std::fs::remove_file(&procs_path).expect("remove symlink procs");
    }

    // 5. Negative release: host mismatch and unknown lease fail closed.
    assert!(
        super::release::execute_release(&super::input::ComputeReleaseArgs {
            lease: String::from("alloc-nonexistent"),
            state_root: state_dir.path().to_path_buf(),
            cgroup_root: Some(cgroup_dir.path().to_path_buf()),
            host_id: None,
            json: true,
        })
        .is_err()
    );
    assert!(
        super::release::execute_release(&super::input::ComputeReleaseArgs {
            lease: String::from("alloc-op-exec-release-1"),
            state_root: state_dir.path().to_path_buf(),
            cgroup_root: Some(cgroup_dir.path().to_path_buf()),
            host_id: Some(String::from("different-host-id")),
            json: true,
        })
        .is_err()
    );

    // 6. Positive release: tears down cgroup leaf and removes lease from ledger.
    let rel_receipt = super::release::execute_release(&super::input::ComputeReleaseArgs {
        lease: String::from("alloc-op-exec-release-1"),
        state_root: state_dir.path().to_path_buf(),
        cgroup_root: Some(cgroup_dir.path().to_path_buf()),
        host_id: None,
        json: true,
    })
    .expect("release lease");
    assert!(rel_receipt.released);
    assert!(rel_receipt.cgroup_removed);
    assert_eq!(rel_receipt.allocation_id, "alloc-op-exec-release-1");
    assert!(!cgroup_dir.path().join(&cgroup_name).exists());
    let after_release =
        super::book::load_live_reservations_readonly(state_dir.path(), probed.offer.observed_at).expect("after");
    assert!(after_release.is_empty());

    // 7. Negative exec: TTL expiry terminates long-running child fail-closed.
    super::claim::run_reserve(&super::input::ComputeReserveArgs {
        view: String::from("view:host-cpu-ram"),
        pools: vec![format!("pool:host-ram={}", 4 * 1_024 * 1_024)],
        consumer: String::from("ttl-tester"),
        operation_id: Some(String::from("op-ttl-timeout-1")),
        ttl_secs: 1,
        state_root: Some(state_dir.path().to_path_buf()),
        cgroup_root: None,
        host_id: None,
        json: true,
    })
    .expect("reserve 1s lease");
    let timeout_receipt = super::exec::execute_exec(&super::input::ComputeExecArgs {
        lease: String::from("alloc-op-ttl-timeout-1"),
        state_root: state_dir.path().to_path_buf(),
        cgroup_root: None,
        host_id: None,
        json: true,
        command: vec![String::from("/usr/bin/env"), String::from("sleep"), String::from("5")],
    })
    .expect("execute timeout command");
    assert!(timeout_receipt.timed_out);
    assert!(!timeout_receipt.succeeded);

    // 8. Negative exec: expired lease is rejected fail-closed.
    let expired_err = super::exec::execute_exec(&super::input::ComputeExecArgs {
        lease: String::from("alloc-op-ttl-timeout-1"),
        state_root: state_dir.path().to_path_buf(),
        cgroup_root: None,
        host_id: None,
        json: true,
        command: vec![String::from("/usr/bin/env"), String::from("true")],
    });
    assert!(expired_err.is_err());
}
