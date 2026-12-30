fn remove_dir_if_exists(path: &std::path::Path) {
    if let Err(err) = std::fs::remove_dir_all(path) {
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound, "cleanup {}: {err}", path.display());
    }
}

#[test]
fn host_fs_cgroup_v2_materializes_and_tears_down_safely() {
    let dir = cap_tempfile::tempdir(cap_tempfile::ambient_authority()).expect("tempdir");
    // Verify validation rejects path traversal.
    assert!(!super::super::host_fs::is_valid_cgroup_leaf("../escape"));
    assert!(!super::super::host_fs::is_valid_cgroup_leaf("a/b"));
    assert!(super::super::host_fs::is_valid_cgroup_leaf("aspen-alloc-01"));
    let _ = dir;

    // Materialize, reject duplicate leaf (atomic create_dir), fail closed on non-empty
    // teardown, then cleanly tear down once emptied.
    let base = std::env::temp_dir().join(format!("aspen-cg-test-{}", super::super::host_fs::now_epoch_millis()));
    remove_dir_if_exists(&base);
    std::fs::create_dir_all(&base).expect("create test base");
    let leaf_path =
        super::super::host_fs::materialize_cgroup_v2(&base, "aspen-leaf-1", Some("100000 100000"), Some(4096))
            .expect("materialize cgroup");
    assert!(leaf_path.join("cpu.max").is_file());
    assert!(leaf_path.join("memory.max").is_file());

    // Second materialize with identical leaf name MUST fail closed (no silent reuse).
    assert!(super::super::host_fs::materialize_cgroup_v2(&base, "aspen-leaf-1", None, None).is_err());

    // Extra child inside leaf causes teardown to fail closed (ENOTEMPTY).
    std::fs::write(leaf_path.join("cgroup.procs"), b"1234\n").expect("write extra file");
    assert!(super::super::host_fs::teardown_cgroup_v2(&base, "aspen-leaf-1").is_err());

    // Removing extra file allows clean teardown.
    std::fs::remove_file(leaf_path.join("cgroup.procs")).expect("remove extra");
    assert!(super::super::host_fs::teardown_cgroup_v2(&base, "aspen-leaf-1").expect("teardown"));
    assert!(!leaf_path.exists());

    // Ancestor symlink MUST be rejected fail-closed.
    #[cfg(unix)]
    {
        let real_dir = base.join("real");
        std::fs::create_dir_all(real_dir.join("child")).expect("create real/child");
        let link_dir = base.join("link");
        std::os::unix::fs::symlink(&real_dir, &link_dir).expect("create symlink");
        assert!(
            super::super::host_fs::materialize_cgroup_v2(&link_dir.join("child"), "aspen-leaf-2", None, None).is_err()
        );
    }

    std::fs::remove_dir_all(&base).expect("cleanup test base");
}

#[test]
fn publish_compute_offer_atomic_writes_0644_and_rejects_symlinks_and_oversized_payloads() {
    let base = std::env::temp_dir().join(format!(
        "aspen-offer-pub-test-{}-{}",
        std::process::id(),
        super::super::host_fs::now_epoch_millis()
    ));
    remove_dir_if_exists(&base);
    std::fs::create_dir_all(&base).expect("create test base");

    // 1. Atomic write into a not-yet-existing nested directory creates regular file with 0644.
    let offer_path = base.join("run/molten/compute-offer.v1.json");
    let payload_v1 = br#"{"schema":"molten.compute.offer.v1","revision":1}"#;
    let written = super::super::host_fs::publish_compute_offer_atomic(&offer_path, payload_v1).expect("publish v1");
    assert_eq!(written, u64::try_from(payload_v1.len()).expect("len fits u64"));
    let meta = std::fs::symlink_metadata(&offer_path).expect("offer metadata");
    assert!(meta.is_file());
    assert!(!meta.file_type().is_symlink());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        assert_eq!(meta.permissions().mode() & 0o777, 0o644);
        let dir_meta = std::fs::symlink_metadata(base.join("run/molten")).expect("parent dir metadata");
        assert_eq!(dir_meta.permissions().mode() & 0o777, 0o755);
    }
    assert_eq!(std::fs::read(&offer_path).expect("read v1"), payload_v1);

    // 2. Overwrite replaces atomically with zero leftover temp files.
    let payload_v2 = br#"{"schema":"molten.compute.offer.v1","revision":2}"#;
    super::super::host_fs::publish_compute_offer_atomic(&offer_path, payload_v2).expect("publish v2");
    assert_eq!(std::fs::read(&offer_path).expect("read v2"), payload_v2);
    let entries: Vec<_> = std::fs::read_dir(base.join("run/molten"))
        .expect("read dir")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(entries, vec![String::from("compute-offer.v1.json")]);

    // 3. Empty and >65,536 byte payloads are rejected fail-closed.
    assert!(super::super::host_fs::publish_compute_offer_atomic(&offer_path, b"").is_err());
    let oversized = vec![b' '; super::super::MAX_COMPUTE_OFFER_PUBLISH_BYTES + 1];
    assert!(super::super::host_fs::publish_compute_offer_atomic(&offer_path, &oversized).is_err());

    // 4. Parent-dir traversal '..' and directory targets are rejected fail-closed.
    assert!(super::super::host_fs::publish_compute_offer_atomic(&base.join("run/../escape.json"), payload_v1).is_err());
    assert!(super::super::host_fs::publish_compute_offer_atomic(&base.join("run/molten"), payload_v1).is_err());

    // 5. Symlink target and symlink ancestor MUST fail closed without modifying victim.
    #[cfg(unix)]
    {
        let victim = base.join("victim.json");
        std::fs::write(&victim, b"ORIGINAL_VICTIM").expect("write victim");
        let sym_target = base.join("offer-symlink.json");
        std::os::unix::fs::symlink(&victim, &sym_target).expect("symlink target");
        assert!(super::super::host_fs::publish_compute_offer_atomic(&sym_target, payload_v1).is_err());
        assert_eq!(std::fs::read(&victim).expect("read victim"), b"ORIGINAL_VICTIM");

        let real_dir = base.join("real_dir");
        std::fs::create_dir_all(&real_dir).expect("create real_dir");
        let link_dir = base.join("link_dir");
        std::os::unix::fs::symlink(&real_dir, &link_dir).expect("symlink dir");
        let through_link = link_dir.join("nested/compute-offer.v1.json");
        assert!(super::super::host_fs::publish_compute_offer_atomic(&through_link, payload_v1).is_err());
        assert!(!real_dir.join("nested/compute-offer.v1.json").exists());
    }

    std::fs::remove_dir_all(&base).expect("cleanup test base");
}

#[test]
fn publish_compute_offer_atomic_preserves_colliding_stage_entries_and_retries() {
    let base = std::env::temp_dir().join(format!(
        "aspen-offer-collide-test-{}-{}",
        std::process::id(),
        super::super::host_fs::now_epoch_millis()
    ));
    remove_dir_if_exists(&base);
    std::fs::create_dir_all(&base).expect("create test base");

    let pid = std::process::id();
    let offer_path = base.join("compute-offer.v1.json");
    let payload = br#"{"schema":"molten.compute.offer.v1","revision":7}"#;

    // Pre-populate colliding regular file at seq 0 and colliding symlink at seq 1.
    let collide_file = base.join(format!(".compute-offer.v1.json.tmp-{pid}-0"));
    std::fs::write(&collide_file, b"PREEXISTING_FILE").expect("write collide file");
    let victim = base.join("victim.txt");
    std::fs::write(&victim, b"UNTOUCHED_VICTIM").expect("write victim");
    let collide_link = base.join(format!(".compute-offer.v1.json.tmp-{pid}-1"));
    #[cfg(unix)]
    std::os::unix::fs::symlink(&victim, &collide_link).expect("create collide symlink");
    #[cfg(not(unix))]
    std::fs::write(&collide_link, b"PREEXISTING_SECOND").expect("write collide second");

    // Publisher starting at seq 0 must skip seq 0 and seq 1 without unlinking either, then
    // succeed on seq 2.
    let mut seq = 0_u64;
    let written = super::super::emit::publish_compute_offer_atomic_with_seq(&offer_path, payload, || {
        let current = seq;
        seq = seq.saturating_add(1);
        current
    })
    .expect("publish after retrying past collisions");
    assert_eq!(written, u64::try_from(payload.len()).expect("len fits u64"));
    assert_eq!(seq, 3);
    assert_eq!(std::fs::read(&offer_path).expect("read published"), payload);
    assert_eq!(std::fs::read(&collide_file).expect("preexisting file preserved"), b"PREEXISTING_FILE");
    #[cfg(unix)]
    {
        let link_meta = std::fs::symlink_metadata(&collide_link).expect("preexisting symlink preserved");
        assert!(link_meta.file_type().is_symlink());
        assert_eq!(std::fs::read(&victim).expect("victim untouched"), b"UNTOUCHED_VICTIM");
    }

    // Exhausting all 16 retry slots fails closed AND never unlinks any pre-existing entry.
    let exhaust_dir = base.join("exhaust");
    std::fs::create_dir_all(&exhaust_dir).expect("create exhaust dir");
    let exhaust_offer = exhaust_dir.join("compute-offer.v1.json");
    for idx in 0..16_u64 {
        let path = exhaust_dir.join(format!(".compute-offer.v1.json.tmp-{pid}-{idx}"));
        std::fs::write(&path, format!("KEEP-{idx}")).expect("write collider");
    }
    let mut exhaust_seq = 0_u64;
    let res = super::super::emit::publish_compute_offer_atomic_with_seq(&exhaust_offer, payload, || {
        let current = exhaust_seq;
        exhaust_seq = exhaust_seq.saturating_add(1);
        current
    });
    assert!(res.is_err(), "exhausted colliding stage slots must fail closed");
    assert!(!exhaust_offer.exists());
    for idx in 0..16_u64 {
        let path = exhaust_dir.join(format!(".compute-offer.v1.json.tmp-{pid}-{idx}"));
        assert_eq!(std::fs::read_to_string(&path).expect("collider preserved"), format!("KEEP-{idx}"));
    }

    std::fs::remove_dir_all(&base).expect("cleanup test base");
}
