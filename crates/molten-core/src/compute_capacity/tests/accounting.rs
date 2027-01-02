use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

fn tenstorrent_view(id: &str, granularity: Granularity, backing_pools: &[&str]) -> View {
    View {
        id: id.into(),
        device_id: "mmio-device".into(),
        partition_id: None,
        granularity,
        backing_pools: backing_pools.iter().map(|pool_id| (*pool_id).into()).collect(),
        is_grouping_enforced: true,
    }
}

fn tenstorrent_offer() -> Offer {
    let mut tt = offer("tt-host", false);
    tt.compatibility.backend = Some("tt-metal".into());
    tt.compatibility.runtime = Some("tt-runtime".into());
    tt.compatibility.topology = Some("galaxy-rev-c".into());
    tt.pools = ["chip-mmio", "chip-remote-a", "chip-remote-b"]
        .into_iter()
        .map(|id| pool(id, PoolKind::Chips, 1, Some(1), false))
        .collect();
    tt.views = vec![
        tenstorrent_view("chip", Granularity::Chip, &["chip-mmio"]),
        tenstorrent_view("tray", Granularity::Tray, &["chip-mmio", "chip-remote-a"]),
        tenstorrent_view("mesh-1", Granularity::Mesh, &["chip-mmio", "chip-remote-a"]),
        tenstorrent_view("mesh-2", Granularity::Mesh, &["chip-remote-a", "chip-remote-b"]),
    ];
    tt
}

struct TenstorrentSpec<'a> {
    view: &'a str,
    operation: &'a str,
    claims: &'a [&'a str],
}

fn tenstorrent_request(spec: TenstorrentSpec<'_>) -> ReservationInput {
    let TenstorrentSpec {
        view,
        operation,
        claims,
    } = spec;
    let mut request = input(TestRequest {
        host: "tt-host",
        operation,
        memory: "chip-mmio",
        amount: 1,
    });
    request.compatibility.backend = Some("tt-metal".into());
    request.compatibility.runtime = Some("tt-runtime".into());
    request.compatibility.topology = Some("galaxy-rev-c".into());
    request.view_id = view.into();
    request.granularity = if view == "chip" {
        Granularity::Chip
    } else if view == "tray" {
        Granularity::Tray
    } else {
        Granularity::Mesh
    };
    request.claims = claims
        .iter()
        .map(|id| Claim {
            pool_id: (*id).into(),
            quantity: 1,
        })
        .collect();
    debug_assert_eq!(request.view_id, view);
    debug_assert_eq!(request.claims.len(), claims.len());
    request
}

// r[verify molten.compute_capacity.backing_pools]
// r[verify molten.compute_capacity.offers]
// r[verify molten.compute_capacity.fixtures]
#[test]
fn compute_capacity_synthetic_tenstorrent_overlap_and_unsupported_grouping() {
    let state = observe(&CapacityState::default(), tenstorrent_offer()).unwrap();
    let request = tenstorrent_request;
    let chip = request(TenstorrentSpec {
        view: "chip",
        operation: "chip-op",
        claims: &["chip-mmio"],
    });
    let tray = request(TenstorrentSpec {
        view: "tray",
        operation: "tray-op",
        claims: &["chip-mmio", "chip-remote-a"],
    });
    let mesh1 = request(TenstorrentSpec {
        view: "mesh-1",
        operation: "mesh1-op",
        claims: &["chip-mmio", "chip-remote-a"],
    });
    let mesh2 = request(TenstorrentSpec {
        view: "mesh-2",
        operation: "mesh2-op",
        claims: &["chip-remote-a", "chip-remote-b"],
    });
    let after_chip = reserved(&state, &chip);
    assert_eq!(eligibility(&after_chip, &tray), Eligibility::Rejected(CapacityIssue::InsufficientCapacity));
    assert_eq!(eligibility(&after_chip, &mesh1), Eligibility::Rejected(CapacityIssue::InsufficientCapacity));
    let after_mesh2 = reserved(&state, &mesh2);
    assert_eq!(eligibility(&after_mesh2, &tray), Eligibility::Rejected(CapacityIssue::InsufficientCapacity));
    assert_eq!(eligibility(&after_mesh2, &mesh1), Eligibility::Rejected(CapacityIssue::InsufficientCapacity));
    let mut unsupported = state.clone();
    unsupported
        .offers
        .get_mut("tt-host")
        .unwrap()
        .views
        .retain(|view| view.granularity == Granularity::Chip);
    assert_eq!(eligibility(&unsupported, &mesh1), Eligibility::Rejected(CapacityIssue::Unsupported));
    let mut unenforced = state.clone();
    unenforced.offers.get_mut("tt-host").unwrap().views[2].is_grouping_enforced = false;
    assert_eq!(eligibility(&unenforced, &mesh1), Eligibility::Rejected(CapacityIssue::Unsupported));
    assert_eq!(
        eligibility(
            &state,
            &request(TenstorrentSpec {
                view: "mesh-1",
                operation: "partial",
                claims: &["chip-mmio"]
            })
        ),
        Eligibility::Rejected(CapacityIssue::Unsupported)
    );
}

// r[verify molten.compute_capacity.backing_pools]
#[test]
fn compute_capacity_observed_free_debits_only_new_allocations() {
    let mut state = two_hosts();
    let host = state.offers.get_mut("host-b").unwrap();
    host.pools.retain(|pool| pool.id == "shared-memory");
    host.views[0].backing_pools = vec!["shared-memory".into()];
    host.pools[0].observed_free = Some(70); // 30 bytes consumed outside the allocator.
    host.pools[0].is_observation_debited = true;
    let mut first = input(TestRequest {
        host: "host-b",
        operation: "first",
        memory: "shared-memory",
        amount: 50,
    });
    first.claims.pop();
    state = reserved(&state, &first);
    let mut second = input(TestRequest {
        host: "host-b",
        operation: "second",
        memory: "shared-memory",
        amount: 21,
    });
    second.claims.pop();
    assert_eq!(eligibility(&state, &second), Eligibility::Rejected(CapacityIssue::InsufficientCapacity));
    second.claims[0].quantity = 20;
    state = reserved(&state, &second);
    assert_eq!(
        charged(&state, admission::PoolKey {
            host_id: "host-b",
            pool_id: "shared-memory"
        }),
        Some(70)
    );
}

// r[verify molten.compute_capacity.offers]
// r[verify molten.compute_capacity.fixtures]
#[test]
fn compute_capacity_rejects_unbounded_and_ambiguous_offers() {
    let mut unbounded = offer("host", false);
    unbounded.views[0].device_id = "x".repeat(MAX_TEXT + 1);
    assert_eq!(validate_offer(&unbounded), Err(CapacityIssue::InvalidInput));
    let mut duplicate = offer("host", false);
    duplicate.pools.push(duplicate.pools[0].clone());
    assert_eq!(validate_offer(&duplicate), Err(CapacityIssue::InvalidInput));
    let mut impossible = offer("host", false);
    impossible.pools[0].observed_used = Some(80);
    impossible.pools[0].observed_free = Some(30);
    assert_eq!(validate_offer(&impossible), Err(CapacityIssue::InvalidInput));
    let state = observe(&CapacityState::default(), offer("host", false)).unwrap();
    let mut stale = offer("host", false);
    stale.revision = 1;
    assert_eq!(observe(&state, stale), Err(CapacityIssue::Stale));
}

// r[verify molten.compute_capacity.backing_pools]
#[test]
fn compute_capacity_exhaustive_small_pool_pairs_never_oversubscribe() {
    for first_amount in 1..=10 {
        for second_amount in 1..=10 {
            let mut snapshot = offer("host-b", true);
            snapshot.pools.retain(|pool| pool.id == "shared-memory");
            snapshot.pools[0].total = 10;
            snapshot.pools[0].allocatable = 10;
            snapshot.pools[0].observed_free = Some(10);
            snapshot.views[0].backing_pools = vec!["shared-memory".into()];
            let initial = observe(&CapacityState::default(), snapshot).unwrap();
            let mut first = input(TestRequest {
                host: "host-b",
                operation: "first",
                memory: "shared-memory",
                amount: first_amount,
            });
            first.claims.pop();
            let state = reserved(&initial, &first);
            let mut second = input(TestRequest {
                host: "host-b",
                operation: "second",
                memory: "shared-memory",
                amount: second_amount,
            });
            second.claims.pop();
            let outcome = reserve(&state, &second);
            let can_fit = first_amount.checked_add(second_amount).is_some_and(|sum| sum <= 10);
            assert_eq!(matches!(outcome.decision, ReservationOutcome::Reserved { .. }), can_fit);
            assert!(
                charged(&outcome.state, admission::PoolKey {
                    host_id: "host-b",
                    pool_id: "shared-memory"
                })
                .unwrap()
                    <= 10
            );
        }
    }
}

// r[verify molten.compute_capacity.backing_pools]
// r[verify molten.compute_capacity.offers]
#[test]
fn compute_capacity_delayed_debited_observation_uses_captured_charge_cursor() {
    let mut snapshot = offer("host-b", true);
    snapshot.pools.retain(|pool| pool.id == "shared-memory");
    snapshot.views[0].backing_pools = vec!["shared-memory".into()];
    let initial = observe(&CapacityState::default(), snapshot).unwrap();
    let mut first = input(TestRequest {
        host: "host-b",
        operation: "first",
        memory: "shared-memory",
        amount: 40,
    });
    first.claims.pop();
    let state = reserved(&initial, &first); // Charge at tick 20, cursor 1.
    let mut late = state.offers["host-b"].clone();
    late.revision = 2;
    late.observed_at = 19; // Captured before that charge, delivered afterward.
    late.pools[0].is_observation_debited = true;
    late.observation_charge_cursor = Some(0);
    let delayed = observe(&state, late.clone()).unwrap();
    let mut second = input(TestRequest {
        host: "host-b",
        operation: "second",
        memory: "shared-memory",
        amount: 61,
    });
    second.claims.pop();
    second.offer_revision = 2;
    assert_eq!(eligibility(&delayed, &second), Eligibility::Rejected(CapacityIssue::InsufficientCapacity));
    second.claims[0].quantity = 60;
    assert_eq!(eligibility(&delayed, &second), Eligibility::Eligible);
    let mut falsely_debited = late.clone();
    falsely_debited.observation_charge_cursor = Some(state.charge_cursor);
    assert_eq!(observe(&state, falsely_debited), Err(CapacityIssue::InsufficientEvidence));

    // A missing basis must never assume that any active charge was already observed.
    late.observation_charge_cursor = None;
    late.pools[0].observed_free = Some(60);
    let unknown = observe(&state, late.clone()).unwrap();
    second.claims[0].quantity = 21;
    assert_eq!(eligibility(&unknown, &second), Eligibility::Rejected(CapacityIssue::InsufficientCapacity));
    second.claims[0].quantity = 20;
    assert_eq!(eligibility(&unknown, &second), Eligibility::Eligible);
    late.observation_charge_cursor = Some(state.charge_cursor + 1);
    assert_eq!(observe(&state, late), Err(CapacityIssue::InsufficientEvidence));
}
