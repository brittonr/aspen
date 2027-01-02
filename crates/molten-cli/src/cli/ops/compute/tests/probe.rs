#[test]
fn compute_offers_and_top_are_strictly_readonly_on_live_host() {
    let dir = tempfile::tempdir().expect("tempdir");
    assert!(std::fs::read_dir(dir.path()).expect("read_dir").next().is_none());

    let probed = super::super::probe_live_host_readonly(None, None).expect("live probe");
    let json = super::super::format::render_offers_json(&probed).expect("offers json");
    let parsed: serde_json::Value = serde_json::from_str(&json).expect("parse offers json");
    assert_eq!(parsed["offer"]["schema"], "molten.compute.offer.v1");

    let top_text =
        super::super::format::render_compute_top(&probed, super::super::format::ComputeStoreState::Stateless, &[]);
    assert!(top_text.contains("ASPEN COMPUTE TOP"));
    assert!(top_text.len() <= super::super::format::MAX_COMPUTE_TOP_RENDER_BYTES);

    // Run top command against empty state_root and prove zero mutation.
    super::super::run_top(&super::super::input::ComputeTopArgs {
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
    let probed = super::super::probe_live_host_readonly(None, None).expect("live probe");
    let ram_pool = probed.offer.pools.iter().find(|p| p.id == "pool:host-ram").expect("host-ram pool");
    let over_half = (ram_pool.allocatable / 2).saturating_add(1024);

    // First durable reservation claiming >50% of host RAM succeeds and persists to state_root.
    super::super::actions::claim::run_reserve(&super::super::input::ComputeReserveArgs {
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
        super::super::book::load_live_reservations_readonly(state_dir.path(), probed.offer.observed_at).expect("load");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].allocation_id, "alloc-op-cli-durable-1");
    let rendered =
        super::super::format::render_compute_top(&probed, super::super::format::ComputeStoreState::Present, &loaded);
    assert!(rendered.contains("RESERVATIONS      | active=1"));
    assert!(rendered.contains("alloc-op-cli-durable-1"));

    // Second invocation attempting to reserve >50% again MUST fail closed (cross-invocation
    // accounting!).
    let oversub = super::super::actions::claim::run_reserve(&super::super::input::ComputeReserveArgs {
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
    assert_reserve_rejects_invalid_pools_and_bounds();
}

fn assert_reserve_rejects_invalid_pools_and_bounds() {
    // B1: Duplicate pool claims rejected.
    assert!(
        super::super::actions::claim::parse_pool_claims(&[
            String::from("pool:host-ram=1024"),
            String::from("pool:host-ram=1024"),
        ])
        .is_err()
    );

    // B6: Pool not belonging to target view rejected fail-closed.
    let wrong_pool = super::super::actions::claim::run_reserve(&super::super::input::ComputeReserveArgs {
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
    for bad_ttl in [0_u64, super::super::MAX_RESERVATION_TTL_SECS + 1] {
        let err = super::super::actions::claim::run_reserve(&super::super::input::ComputeReserveArgs {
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
    assert!(
        super::super::input::validate_identifier("bad\nconsumer", super::super::input::FieldName("--consumer"))
            .is_err()
    );
    assert!(super::super::actions::claim::parse_pool_claims(&[String::from("missing_equals")]).is_err());
}
