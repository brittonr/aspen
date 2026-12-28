use super::MAX_RESERVATION_TTL_SECS;
use super::args::ComputeReserveArgs;
use super::args::ComputeTopArgs;
use super::args::validate_cli_id;
use super::ledger::load_live_reservations_readonly;
use super::probe_live_host_readonly;
use super::render::MAX_COMPUTE_TOP_RENDER_BYTES;
use super::render::render_compute_top;
use super::render::render_offers_json;
use super::reserve::parse_pool_claims;
use super::reserve::run_reserve;
use super::run_top;

#[test]
fn compute_offers_and_top_are_strictly_readonly_on_live_host() {
    let dir = tempfile::tempdir().expect("tempdir");
    assert!(std::fs::read_dir(dir.path()).expect("read_dir").next().is_none());

    let probed = probe_live_host_readonly(None, None).expect("live probe");
    let json = render_offers_json(&probed).expect("offers json");
    let parsed: serde_json::Value = serde_json::from_str(&json).expect("parse offers json");
    assert_eq!(parsed["offer"]["schema"], "molten.compute.offer.v1");

    let top_text = render_compute_top(&probed, false, &[]);
    assert!(top_text.contains("ASPEN COMPUTE TOP"));
    assert!(top_text.len() <= MAX_COMPUTE_TOP_RENDER_BYTES);

    // Run top command against empty state_root and prove zero mutation.
    run_top(&ComputeTopArgs {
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
    let probed = probe_live_host_readonly(None, None).expect("live probe");
    let ram_pool = probed.offer.pools.iter().find(|p| p.id == "pool:host-ram").expect("host-ram pool");
    let over_half = (ram_pool.allocatable / 2).saturating_add(1024);

    // First durable reservation claiming >50% of host RAM succeeds and persists to state_root.
    run_reserve(&ComputeReserveArgs {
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
    let loaded = load_live_reservations_readonly(state_dir.path(), probed.offer.observed_at).expect("load");
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].allocation_id, "alloc-op-cli-durable-1");
    let rendered = render_compute_top(&probed, true, &loaded);
    assert!(rendered.contains("RESERVATIONS      | active=1"));
    assert!(rendered.contains("alloc-op-cli-durable-1"));

    // Second invocation attempting to reserve >50% again MUST fail closed (cross-invocation
    // accounting!).
    let oversub = run_reserve(&ComputeReserveArgs {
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
    assert!(parse_pool_claims(&[String::from("pool:host-ram=1024"), String::from("pool:host-ram=1024")]).is_err());

    // B6: Pool not belonging to target view rejected fail-closed.
    let wrong_pool = run_reserve(&ComputeReserveArgs {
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
    for bad_ttl in [0_u64, MAX_RESERVATION_TTL_SECS + 1] {
        let err = run_reserve(&ComputeReserveArgs {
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
    assert!(validate_cli_id("bad\nconsumer", "--consumer").is_err());
    assert!(parse_pool_claims(&[String::from("missing_equals")]).is_err());
}
