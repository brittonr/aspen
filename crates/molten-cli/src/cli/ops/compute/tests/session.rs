fn seed_lease_with_cgroup(
    state_dir: &std::path::Path,
    cgroup_dir: &std::path::Path,
) -> (molten::compute_capacity::ProbedHostResources, String) {
    super::super::actions::claim::run_reserve(&super::super::input::ComputeReserveArgs {
        view: String::from("view:host-cpu-ram"),
        pools: vec![format!("pool:host-ram={}", 16 * 1_024 * 1_024)],
        consumer: String::from("exec-tester"),
        operation_id: Some(String::from("op-exec-release-1")),
        ttl_secs: 60,
        state_root: Some(state_dir.to_path_buf()),
        cgroup_root: Some(cgroup_dir.to_path_buf()),
        host_id: None,
        json: true,
    })
    .expect("reserve lease with cgroup");

    let probed = super::super::probe_live_host_readonly(None, None).expect("live probe");
    let mut loaded =
        super::super::book::load_live_reservations_readonly(state_dir, probed.offer.observed_at).expect("load");
    assert_eq!(loaded.len(), 1);
    let cgroup_name = loaded[0].cgroup_name.clone().expect("persisted cgroup_name");
    assert!(cgroup_dir.join(&cgroup_name).is_dir());

    loaded[0].env_vars.insert(String::from("ROCR_VISIBLE_DEVICES"), String::from("0"));
    super::super::book::persist_live_reservations(state_dir, loaded).expect("persist env");
    (probed, cgroup_name)
}

fn assert_exec_positive_and_negative_cases(
    state_dir: &std::path::Path,
    cgroup_dir: &std::path::Path,
    cgroup_name: &str,
    observed_at: u64,
) {
    let exec_receipt = super::super::actions::launch::execute_exec(&super::super::input::ComputeExecArgs {
        lease: String::from("alloc-op-exec-release-1"),
        state_root: state_dir.to_path_buf(),
        cgroup_root: Some(cgroup_dir.to_path_buf()),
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
    let procs_text =
        std::fs::read_to_string(cgroup_dir.join(cgroup_name).join("cgroup.procs")).expect("read mock cgroup.procs");
    assert!(procs_text.trim().parse::<u32>().is_ok_and(|pid| pid > 0));
    let still_live = super::super::book::load_live_reservations_readonly(state_dir, observed_at).expect("still live");
    assert_eq!(still_live.len(), 1);

    let nonzero_args = super::super::input::ComputeExecArgs {
        lease: String::from("alloc-op-exec-release-1"),
        state_root: state_dir.to_path_buf(),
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
    let nonzero_receipt = super::super::actions::launch::execute_exec(&nonzero_args).expect("execute nonzero");
    assert!(!nonzero_receipt.succeeded);
    assert_eq!(nonzero_receipt.exit_code, Some(7));
    assert!(super::super::actions::launch::run_exec(&nonzero_args).is_err());

    assert!(
        super::super::actions::launch::execute_exec(&super::super::input::ComputeExecArgs {
            lease: String::from("alloc-nonexistent"),
            state_root: state_dir.to_path_buf(),
            cgroup_root: None,
            host_id: None,
            json: true,
            command: vec![String::from("/usr/bin/env"), String::from("true")],
        })
        .is_err()
    );
    assert!(
        super::super::actions::launch::execute_exec(&super::super::input::ComputeExecArgs {
            lease: String::from("alloc-op-exec-release-1"),
            state_root: state_dir.to_path_buf(),
            cgroup_root: None,
            host_id: Some(String::from("different-host-id")),
            json: true,
            command: vec![String::from("/usr/bin/env"), String::from("true")],
        })
        .is_err()
    );
}

#[cfg(unix)]
fn assert_symlink_cgroup_procs_fails_closed(
    state_dir: &std::path::Path,
    cgroup_dir: &std::path::Path,
    cgroup_name: &str,
) {
    let procs_path = cgroup_dir.join(cgroup_name).join("cgroup.procs");
    std::fs::remove_file(&procs_path).expect("remove mock procs");
    let victim = state_dir.join("victim.txt");
    std::fs::write(&victim, b"UNTOUCHED").expect("write victim");
    std::os::unix::fs::symlink(&victim, &procs_path).expect("symlink procs");
    let sentinel = state_dir.join("should-not-exist");
    let sym_err = super::super::actions::launch::execute_exec(&super::super::input::ComputeExecArgs {
        lease: String::from("alloc-op-exec-release-1"),
        state_root: state_dir.to_path_buf(),
        cgroup_root: Some(cgroup_dir.to_path_buf()),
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

fn assert_release_and_ttl_expiry(
    state_dir: &std::path::Path,
    cgroup_dir: &std::path::Path,
    cgroup_name: &str,
    observed_at: u64,
) {
    assert!(
        super::super::actions::teardown::execute_release(&super::super::input::ComputeReleaseArgs {
            lease: String::from("alloc-nonexistent"),
            state_root: state_dir.to_path_buf(),
            cgroup_root: Some(cgroup_dir.to_path_buf()),
            host_id: None,
            json: true,
        })
        .is_err()
    );
    assert!(
        super::super::actions::teardown::execute_release(&super::super::input::ComputeReleaseArgs {
            lease: String::from("alloc-op-exec-release-1"),
            state_root: state_dir.to_path_buf(),
            cgroup_root: Some(cgroup_dir.to_path_buf()),
            host_id: Some(String::from("different-host-id")),
            json: true,
        })
        .is_err()
    );

    let rel_receipt = super::super::actions::teardown::execute_release(&super::super::input::ComputeReleaseArgs {
        lease: String::from("alloc-op-exec-release-1"),
        state_root: state_dir.to_path_buf(),
        cgroup_root: Some(cgroup_dir.to_path_buf()),
        host_id: None,
        json: true,
    })
    .expect("release lease");
    assert!(rel_receipt.released);
    assert!(rel_receipt.cgroup_removed);
    assert_eq!(rel_receipt.allocation_id, "alloc-op-exec-release-1");
    assert!(!cgroup_dir.join(cgroup_name).exists());
    let after_release = super::super::book::load_live_reservations_readonly(state_dir, observed_at).expect("after");
    assert!(after_release.is_empty());

    super::super::actions::claim::run_reserve(&super::super::input::ComputeReserveArgs {
        view: String::from("view:host-cpu-ram"),
        pools: vec![format!("pool:host-ram={}", 4 * 1_024 * 1_024)],
        consumer: String::from("ttl-tester"),
        operation_id: Some(String::from("op-ttl-timeout-1")),
        ttl_secs: 1,
        state_root: Some(state_dir.to_path_buf()),
        cgroup_root: None,
        host_id: None,
        json: true,
    })
    .expect("reserve 1s lease");
    let timeout_receipt = super::super::actions::launch::execute_exec(&super::super::input::ComputeExecArgs {
        lease: String::from("alloc-op-ttl-timeout-1"),
        state_root: state_dir.to_path_buf(),
        cgroup_root: None,
        host_id: None,
        json: true,
        command: vec![String::from("/usr/bin/env"), String::from("sleep"), String::from("5")],
    })
    .expect("execute timeout command");
    assert!(timeout_receipt.timed_out);
    assert!(!timeout_receipt.succeeded);

    let expired_err = super::super::actions::launch::execute_exec(&super::super::input::ComputeExecArgs {
        lease: String::from("alloc-op-ttl-timeout-1"),
        state_root: state_dir.to_path_buf(),
        cgroup_root: None,
        host_id: None,
        json: true,
        command: vec![String::from("/usr/bin/env"), String::from("true")],
    });
    assert!(expired_err.is_err());
}

#[test]
fn compute_exec_and_release_lifecycle_enforces_cgroup_env_ttl_and_fails_closed() {
    let state_dir = tempfile::tempdir().expect("state tempdir");
    let cgroup_dir = tempfile::tempdir().expect("cgroup tempdir");
    let (probed, cgroup_name) = seed_lease_with_cgroup(state_dir.path(), cgroup_dir.path());
    assert_exec_positive_and_negative_cases(
        state_dir.path(),
        cgroup_dir.path(),
        &cgroup_name,
        probed.offer.observed_at,
    );
    #[cfg(unix)]
    assert_symlink_cgroup_procs_fails_closed(state_dir.path(), cgroup_dir.path(), &cgroup_name);
    assert_release_and_ttl_expiry(state_dir.path(), cgroup_dir.path(), &cgroup_name, probed.offer.observed_at);
}
