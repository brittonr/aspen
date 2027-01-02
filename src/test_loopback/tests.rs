use super::*;

/// The ports a reliability harness cluster reserves: three nodes, three sockets each.
const CLUSTER: usize = 9;
const LOCALHOST: std::net::Ipv4Addr = std::net::Ipv4Addr::LOCALHOST;
/// The second loopback address the explicit-bind node tests use.
const EXPLICIT: std::net::Ipv4Addr = std::net::Ipv4Addr::new(127, 0, 0, 2);
/// Set in the process an alone test starts to run its check.
const ALONE_ENV: &str = "MOLTEN_TEST_PORT_CHECK";
const MODULE: &str = "test_loopback::tests::";

fn ephemeral_range() -> String {
    std::fs::read_to_string(EPHEMERAL_RANGE).expect("ephemeral range")
}

/// Ports no reservation is ever handed: every reservation scans at or above the candidate floor.
fn isolated(range: &str) -> Vec<u16> {
    outside(range, 4_096..=CANDIDATE_FLOOR - 1).expect("ports below the candidate floor")
}

fn sorted(ports: &[u16]) -> std::collections::BTreeSet<u16> {
    ports.iter().copied().collect()
}

/// A process that another thread of this process spawns holds a copy of every descriptor open at
/// that moment until it executes, so a dropped claim or probe stays bound that long. `check` runs
/// alone, in this test binary re-executed with one test thread and only the test `name`.
fn alone(name: &str, check: fn()) {
    if std::env::var_os(ALONE_ENV).is_some() {
        check();
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args([
            "--exact",
            &format!("{MODULE}{name}"),
            "--nocapture",
            "--test-threads",
            "1",
        ])
        .env(ALONE_ENV, "1")
        .stdin(std::process::Stdio::null())
        .output()
        .expect("check process");
    let (stdout, stderr) = (String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success(), "check process failed:\n{stdout}\n{stderr}");
    assert!(stdout.contains("test result: ok. 1 passed"), "check process ran no check:\n{stdout}");
}

#[test]
fn candidates_lie_outside_the_ephemeral_range_and_a_malformed_range_is_denied() {
    let expected = (CANDIDATE_FLOOR..32_768).chain(61_000..=u16::MAX).collect::<Vec<_>>();
    assert_eq!(candidates("32768\t60999\n").expect("default range"), expected);
    assert_eq!(candidates("1024 65000").expect("range below the top"), (65_001..=u16::MAX).collect::<Vec<_>>());
    for malformed in ["", "32768", "60999 32768", "x 60999", "1 2 3", "32768 65536"] {
        assert!(candidates(malformed).is_err(), "{malformed:?}");
    }
    assert!(candidates("1024 65535").is_err(), "a range covering every candidate leaves none");
}

// r[verify molten.testing.reliability_harness_port_lanes]
#[test]
fn a_claimed_port_cannot_be_claimed_again_until_its_claim_drops() {
    alone("a_claimed_port_cannot_be_claimed_again_until_its_claim_drops", claim_and_release);
}

/// A cluster's ports are distinct candidates and held against a second claim; a reservation among
/// isolated ports frees its port when its claims drop.
fn claim_and_release() {
    let range = ephemeral_range();
    let (ports, claims) = claim_ports(LOCALHOST, CLUSTER).expect("cluster ports");
    let ports = sorted(&ports);
    assert_eq!(ports.len(), CLUSTER, "distinct across both protocols");
    assert!(ports.is_subset(&sorted(&candidates(&range).expect("candidates"))), "outside the ephemeral range");
    let held = *ports.first().expect("a port");
    assert!(claim(LOCALHOST, held).expect("claim attempt").is_none(), "a held port cannot be claimed");
    drop(claims);
    // No reservation can be handed an isolated port between the drop and the claim below.
    let isolated = isolated(&range);
    let (ports, claims) = reserve_among(LOCALHOST, &isolated, ScanWindow {
        start: next_start(isolated.len()),
        count: CLUSTER,
    })
    .expect("ports");
    let first = *sorted(&ports).first().expect("a port");
    assert!(claim(LOCALHOST, first).expect("claim attempt").is_none(), "a held port cannot be claimed");
    drop(claims);
    assert!(claim(LOCALHOST, first).expect("claim attempt").is_some(), "a dropped claim frees the port");
}

// r[verify molten.testing.reliability_harness_port_lanes]
#[test]
fn a_reservation_is_never_handed_a_port_another_cluster_holds() {
    let isolated = isolated(&ephemeral_range());
    let (held, _claims) = reserve_among(LOCALHOST, &isolated, ScanWindow {
        start: next_start(isolated.len()),
        count: CLUSTER,
    })
    .expect("ports");
    for start in 0..held.len() {
        let denied = reserve_among(LOCALHOST, &held, ScanWindow { start, count: 1 });
        assert!(denied.is_err(), "every candidate is held; scan from {start}");
    }
}

// r[verify molten.testing.reliability_harness_port_lanes]
#[test]
fn a_cluster_reserved_after_another_dropped_its_claims_is_handed_none_it_released() {
    let (first, claims) = claim_ports(LOCALHOST, CLUSTER).expect("cluster ports");
    drop(claims);
    let (second, _claims) = claim_ports(LOCALHOST, CLUSTER).expect("cluster ports");
    let (released, handed) = (sorted(&first), sorted(&second));
    assert!(released.is_disjoint(&handed), "released {released:?}, handed {handed:?}");
}

// r[verify molten.testing.reliability_harness_port_lanes]
#[test]
fn concurrent_clusters_of_one_process_are_never_handed_a_port_another_released() {
    const THREADS: usize = 4;
    let barrier = std::sync::Barrier::new(THREADS);
    let reserve_four = || {
        barrier.wait();
        (0..4).flat_map(|_| claim_ports(LOCALHOST, CLUSTER).expect("cluster ports").0).collect::<Vec<_>>()
    };
    let handed = std::thread::scope(|scope| {
        let threads = (0..THREADS).map(|_| scope.spawn(reserve_four)).collect::<Vec<_>>();
        threads.into_iter().flat_map(|thread| thread.join().expect("reserving thread")).collect::<Vec<_>>()
    });
    let distinct = sorted(&handed);
    assert_eq!(distinct.len(), handed.len(), "a port was handed to two clusters: {handed:?}");
}

// r[verify molten.testing.claimed_loopback_addresses]
#[test]
fn a_closed_address_refuses_every_connection_and_cannot_be_taken() {
    let closed = closed_address(LOCALHOST).expect("closed address");
    for _ in 0..3 {
        let refused = std::net::TcpStream::connect(closed.address).expect_err("nothing listens");
        assert_eq!(refused.kind(), std::io::ErrorKind::ConnectionRefused, "{refused}");
    }
    assert!(std::net::TcpListener::bind(closed.address).is_err(), "no other socket can listen there");
    let port = closed.address.port();
    assert!(
        reserve_among(LOCALHOST, &[port], ScanWindow { start: 0, count: 1 }).is_err(),
        "no reservation is handed it"
    );
}

// r[verify molten.testing.claimed_loopback_addresses]
#[test]
fn an_address_on_a_second_host_is_claimed_for_every_host_and_probed_on_its_own() {
    alone("an_address_on_a_second_host_is_claimed_for_every_host_and_probed_on_its_own", second_host);
}

/// A claim made for 127.0.0.2 keeps 127.0.0.1 reservations off the port, and the probe on 127.0.0.2
/// sees a socket bound there or on the wildcard address, over either protocol.
fn second_host() {
    let (address, _claim) = claim_address(EXPLICIT).expect("explicit address");
    assert_eq!(address.ip(), std::net::IpAddr::V4(EXPLICIT));
    assert!(std::net::UdpSocket::bind(address).is_ok(), "the claimed address is free to bind");
    assert!(
        reserve_among(LOCALHOST, &[address.port()], ScanWindow { start: 0, count: 1 }).is_err(),
        "claimed for every loopback host"
    );
    let isolated = isolated(&ephemeral_range());
    let (ports, claims) = reserve_among(EXPLICIT, &isolated, ScanWindow {
        start: next_start(isolated.len()),
        count: 1,
    })
    .expect("isolated port");
    let port = *ports.first().expect("a port");
    drop(claims);
    let held = std::net::UdpSocket::bind((EXPLICIT, port)).expect("hold UDP on 127.0.0.2");
    assert!(claim(EXPLICIT, port).expect("claim attempt").is_none(), "UDP held on the host");
    drop(held);
    let held = std::net::TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, port)).expect("hold wildcard TCP");
    assert!(claim(EXPLICIT, port).expect("claim attempt").is_none(), "TCP held on the wildcard address");
    drop(held);
    assert!(claim(EXPLICIT, port).expect("claim attempt").is_some(), "free on 127.0.0.2 once released");
}
