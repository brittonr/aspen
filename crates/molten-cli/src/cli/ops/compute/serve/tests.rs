use super::*;

fn base_args(offer_path: std::path::PathBuf) -> ComputeServeArgs {
    ComputeServeArgs {
        offer_path,
        interval_secs: 1,
        state_root: None,
        once: true,
        max_ticks: None,
        host_id: None,
        authority_id: None,
    }
}

#[test]
fn compute_serve_once_writes_valid_kiln_compatible_offer_json() {
    let dir = tempfile::tempdir().expect("tempdir");
    let offer_path = dir.path().join("compute-offer.v1.json");
    let (_handle, signal) = molten_node_host::serve_loop::ShutdownSignal::pair();

    let summary = execute_serve_loop(&base_args(offer_path.clone()), &signal).expect("serve once");
    assert_eq!(summary.schema, "molten.compute.offer.v1");
    assert_eq!(summary.ticks_completed, 1);
    assert_eq!(summary.revision, 1);
    assert_eq!(summary.topology_generation, 1);
    assert!(summary.observed_at_ms > 0);
    assert!(summary.bytes_written > 0);
    assert!(
        usize::try_from(summary.bytes_written)
            .is_ok_and(|n| n <= molten_node_host::compute_agent::MAX_COMPUTE_OFFER_PUBLISH_BYTES)
    );

    let meta = std::fs::symlink_metadata(&offer_path).expect("metadata");
    assert!(meta.is_file());
    assert!(!meta.file_type().is_symlink());
    let raw = std::fs::read(&offer_path).expect("read offer");
    assert!(raw.len() <= molten_node_host::compute_agent::MAX_COMPUTE_OFFER_PUBLISH_BYTES);

    let parsed: serde_json::Value = serde_json::from_slice(&raw).expect("valid json");
    let obj = parsed.as_object().expect("json object");
    let expected_keys: std::collections::BTreeSet<&str> = [
        "schema",
        "host_id",
        "revision",
        "topology_generation",
        "observed_at_ms",
        "free_cpu_cores",
        "free_memory_mib",
        "total_memory_mib",
        "free_storage_mib",
        "cgroup_v2_delegated",
        "accelerators",
        "warm_model_digests",
        "kv_cache_prefixes",
        "peer_links",
        "views",
    ]
    .into_iter()
    .collect();
    let actual_keys: std::collections::BTreeSet<&str> = obj.keys().map(String::as_str).collect();
    assert_eq!(actual_keys, expected_keys);
    assert_eq!(parsed["schema"], "molten.compute.offer.v1");
    assert_eq!(parsed["revision"], 1);
    assert_eq!(parsed["topology_generation"], 1);
    assert!(parsed["total_memory_mib"].as_u64().is_some_and(|m| m > 0));
    assert!(parsed["free_memory_mib"].as_u64().unwrap_or(u64::MAX) <= parsed["total_memory_mib"].as_u64().unwrap_or(0));
    assert!(parsed["cgroup_v2_delegated"].is_boolean());
    assert!(parsed["views"].as_array().is_some_and(|views| !views.is_empty()));
}

#[test]
fn compute_serve_deducts_active_reservations_and_restores_on_release() {
    let dir = tempfile::tempdir().expect("tempdir");
    let state_dir = tempfile::tempdir().expect("state tempdir");
    let offer_path = dir.path().join("compute-offer.v1.json");
    let (_handle, signal) = molten_node_host::serve_loop::ShutdownSignal::pair();

    let mut args = base_args(offer_path.clone());
    args.state_root = Some(state_dir.path().to_path_buf());

    let baseline_summary = execute_serve_loop(&args, &signal).expect("baseline serve");
    assert_eq!(baseline_summary.active_reservations, 0);
    let baseline_offer: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&offer_path).expect("read baseline")).expect("json");
    let baseline_cpu = baseline_offer["free_cpu_cores"].as_u64().expect("baseline cpu");

    // Reserve 64 MiB of host RAM under view:host-cpu-ram in state_dir.
    super::super::actions::claim::run_reserve(&super::super::input::ComputeReserveArgs {
        view: String::from("view:host-cpu-ram"),
        pools: vec![format!("pool:host-ram={}", 64 * 1_024 * 1_024)],
        consumer: String::from("serve-test"),
        operation_id: Some(String::from("op-serve-deduct-1")),
        ttl_secs: 60,
        state_root: Some(state_dir.path().to_path_buf()),
        cgroup_root: None,
        host_id: None,
        json: true,
    })
    .expect("reserve host ram");

    let reserved_summary = execute_serve_loop(&args, &signal).expect("serve with reservation");
    assert_eq!(reserved_summary.active_reservations, 1);
    let reserved_offer: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&offer_path).expect("read reserved")).expect("json");
    let reserved_cpu = reserved_offer["free_cpu_cores"].as_u64().expect("reserved cpu");
    assert_eq!(reserved_cpu, baseline_cpu.saturating_sub(1));

    // Releasing the lease restores free_cpu_cores and active_reservations on the next tick.
    let release_receipt = super::super::actions::teardown::execute_release(&super::super::input::ComputeReleaseArgs {
        lease: String::from("alloc-op-serve-deduct-1"),
        state_root: state_dir.path().to_path_buf(),
        cgroup_root: None,
        host_id: None,
        json: true,
    })
    .expect("release lease");
    assert!(release_receipt.released);

    let after_summary = execute_serve_loop(&args, &signal).expect("serve after release");
    assert_eq!(after_summary.active_reservations, 0);
    let after_offer: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&offer_path).expect("read after")).expect("json");
    assert_eq!(after_offer["free_cpu_cores"].as_u64().expect("after cpu"), baseline_cpu);
}

#[test]
fn compute_serve_multi_tick_increments_revision_monotonically() {
    let dir = tempfile::tempdir().expect("tempdir");
    let offer_path = dir.path().join("compute-offer.v1.json");
    let (_handle, signal) = molten_node_host::serve_loop::ShutdownSignal::pair();

    let mut args = base_args(offer_path.clone());
    args.once = false;
    args.max_ticks = Some(2);
    args.interval_secs = 1;

    let summary = execute_serve_loop(&args, &signal).expect("serve 2 ticks");
    assert_eq!(summary.ticks_completed, 2);
    assert_eq!(summary.revision, 2);
    assert!(summary.topology_generation >= 1);

    let parsed: serde_json::Value = serde_json::from_slice(&std::fs::read(&offer_path).expect("read")).expect("json");
    assert_eq!(parsed["revision"], 2);
}

#[test]
fn compute_serve_rejects_symlinks_and_invalid_bounds() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (_handle, signal) = molten_node_host::serve_loop::ShutdownSignal::pair();

    // Interval bounds and zero max_ticks rejected fail-closed.
    for bad_interval in [0_u64, molten_node_host::compute_agent::MAX_SERVE_INTERVAL_SECS + 1] {
        let mut args = base_args(dir.path().join("offer.json"));
        args.interval_secs = bad_interval;
        assert!(execute_serve_loop(&args, &signal).is_err());
    }
    let mut zero_ticks = base_args(dir.path().join("offer.json"));
    zero_ticks.once = false;
    zero_ticks.max_ticks = Some(0);
    assert!(execute_serve_loop(&zero_ticks, &signal).is_err());

    #[cfg(unix)]
    {
        let victim = dir.path().join("victim.json");
        std::fs::write(&victim, b"UNTOUCHED").expect("write victim");
        let sym_offer = dir.path().join("sym-offer.json");
        std::os::unix::fs::symlink(&victim, &sym_offer).expect("symlink offer");
        assert!(execute_serve_loop(&base_args(sym_offer), &signal).is_err());
        assert_eq!(std::fs::read(&victim).expect("victim"), b"UNTOUCHED");

        let real_dir = dir.path().join("real");
        std::fs::create_dir_all(&real_dir).expect("create real");
        let sym_dir = dir.path().join("symdir");
        std::os::unix::fs::symlink(&real_dir, &sym_dir).expect("symlink dir");
        assert!(execute_serve_loop(&base_args(sym_dir.join("offer.json")), &signal).is_err());
        assert!(!real_dir.join("offer.json").exists());
    }
}
