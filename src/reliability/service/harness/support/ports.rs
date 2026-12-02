//! Loopback ports for every node: its public TCP endpoint and its Iroh listener and client UDP
//! sockets, distinct across both protocols and owned by the cluster for its whole life.
//!
//! A port the OS assigned and the harness then released can be assigned again to any socket of the
//! test run before its host binds it, or between a host's exit and its restart. The kernel never
//! assigns a port outside its ephemeral range to a socket bound to port 0 or auto-bound on connect,
//! so every port is chosen outside that range. A claim, an abstract Unix socket named after the
//! port, keeps concurrent clusters apart; the kernel drops it when the cluster drops it or its
//! process exits, however it exits. Each reservation of a process starts its scan in its own lane
//! of candidates, so concurrent clusters of one process (the threads of `cargo test`) start apart
//! and a cluster is not handed the ports another cluster of the process just released.

use std::os::linux::net::SocketAddrExt as _;

/// The kernel's ephemeral port range: two decimal bounds, inclusive.
const EPHEMERAL_RANGE: &str = "/proc/sys/net/ipv4/ip_local_port_range";
/// The lowest port a cluster considers, above the registered ports host services commonly hold.
const CANDIDATE_FLOOR: u16 = 10_000;
/// Every node binds its public endpoint, its Iroh listener and its Iroh client.
const PORTS_PER_NODE: usize = 3;
const CLAIM_PREFIX: &str = "molten-reliability-harness-port-";
/// Spreads the first candidate of concurrent harness processes across the candidate ports.
const START_STRIDE: usize = 7_919;
/// Candidates between the first candidates of consecutive reservations of one process: room for a
/// cluster's ports and the ports held elsewhere that its scan skips.
const LANE: usize = 64;

/// Reservations this process has started; each starts its scan one lane after the previous one.
static RESERVATIONS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// One node's addresses.
pub(super) struct Sockets {
    pub endpoint: std::net::SocketAddr,
    pub bind: std::net::SocketAddr,
    pub client: std::net::SocketAddr,
}

/// The cluster's claims on every port it uses; dropping them releases the ports.
pub(super) struct Claims {
    _claims: Vec<std::os::unix::net::UnixListener>,
}

/// Choose and claim every node's public TCP endpoint and Iroh listener/client UDP ports. Each port
/// lies outside the ephemeral range, carries this cluster's claim, and was free on both protocols
/// when claimed.
// r[impl molten.testing.reliability_harness_port_lanes]
pub(super) fn reserve_sockets() -> crate::error::Result<(Vec<Sockets>, Claims)> {
    let candidates = candidates(&std::fs::read_to_string(EPHEMERAL_RANGE).map_err(crate::error::Failure::from)?)?;
    reserve_among(&candidates, next_start(candidates.len()))
}

/// The index of `count` candidates at which this process's next reservation starts: the process's
/// own offset, then one lane per reservation the process started before it. Lanes repeat only after
/// `count / LANE` reservations of one process.
fn next_start(count: usize) -> usize {
    let process = usize::try_from(std::process::id()).unwrap_or_default();
    let reservation = RESERVATIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let offset = process.wrapping_mul(START_STRIDE).checked_rem(count).unwrap_or_default();
    let lane = reservation.wrapping_mul(LANE).checked_rem(count).unwrap_or_default();
    offset.wrapping_add(lane).checked_rem(count).unwrap_or_default()
}

/// Claim a cluster's ports among `candidates`, scanning once around them from index `start`.
fn reserve_among(candidates: &[u16], start: usize) -> crate::error::Result<(Vec<Sockets>, Claims)> {
    let wanted = super::cohort::NODES.len() * PORTS_PER_NODE;
    let mut ports = Vec::with_capacity(wanted);
    let mut claims = Vec::with_capacity(wanted);
    for port in candidates.iter().cycle().skip(start).take(candidates.len()).copied() {
        if let Some(claim) = claim(port)? {
            ports.push(port);
            claims.push(claim);
        }
        if ports.len() == wanted {
            return Ok((sockets(&ports), Claims { _claims: claims }));
        }
    }
    Err(super::cohort::invalid("no free loopback port outside the ephemeral range"))
}

/// The ports at or above the floor that lie outside the ephemeral range named by `range`.
fn candidates(range: &str) -> crate::error::Result<Vec<u16>> {
    outside(range, CANDIDATE_FLOOR..=u16::MAX)
}

/// The ports among `ports` that lie outside the ephemeral range named by `range`.
fn outside(range: &str, ports: std::ops::RangeInclusive<u16>) -> crate::error::Result<Vec<u16>> {
    let malformed = || super::cohort::invalid("malformed kernel ephemeral port range");
    let bounds = range
        .split_whitespace()
        .map(str::parse::<u16>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| malformed())?;
    let [low, high] = <[u16; 2]>::try_from(bounds).map_err(|_| malformed())?;
    let ephemeral = low..=high;
    if ephemeral.is_empty() {
        return Err(malformed());
    }
    let ports = ports.filter(|port| !ephemeral.contains(port)).collect::<Vec<_>>();
    if ports.is_empty() {
        return Err(super::cohort::invalid("the ephemeral range leaves no harness port"));
    }
    Ok(ports)
}

/// Claim `port` for this cluster, or `None` when another cluster claimed it or any socket holds it.
fn claim(port: u16) -> crate::error::Result<Option<std::os::unix::net::UnixListener>> {
    let name = std::os::unix::net::SocketAddr::from_abstract_name(format!("{CLAIM_PREFIX}{port}"))
        .map_err(crate::error::Failure::from)?;
    let Ok(claim) = std::os::unix::net::UnixListener::bind_addr(&name) else {
        return Ok(None);
    };
    Ok(is_free(port).then_some(claim))
}

/// Whether nothing holds `port` on loopback over TCP or UDP. The probes close before a host binds.
fn is_free(port: u16) -> bool {
    let address = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, port));
    std::net::TcpListener::bind(address).is_ok() && std::net::UdpSocket::bind(address).is_ok()
}

fn sockets(ports: &[u16]) -> Vec<Sockets> {
    let loopback = |port: u16| std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, port));
    ports
        .chunks_exact(PORTS_PER_NODE)
        .map(|node| Sockets {
            endpoint: loopback(node[0]),
            bind: loopback(node[1]),
            client: loopback(node[2]),
        })
        .collect()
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

/// The port numbers of a cluster's nodes.
fn numbers_of(sockets: &[Sockets]) -> std::collections::BTreeSet<u16> {
    sockets
        .iter()
        .flat_map(|node| [node.endpoint, node.bind, node.client])
        .map(|address| address.port())
        .collect()
}

/// Ports no cluster is ever handed: every cluster reserves at or above the candidate floor.
fn isolated(range: &str) -> Vec<u16> {
    outside(range, 4_096..=CANDIDATE_FLOOR - 1).expect("ports below the candidate floor")
}

/// Set in the process `a_claimed_port_cannot_be_claimed_again_until_its_claim_drops` starts to run
/// its check alone.
const ALONE_ENV: &str = "MOLTEN_RELIABILITY_HARNESS_PORT_CHECK";
const ALONE_TEST: &str =
    "live_reliability::service::harness::ports::a_claimed_port_cannot_be_claimed_again_until_its_claim_drops";

/// A process that another thread of this process spawns holds a copy of every descriptor open at
/// that moment until it executes, so a dropped claim stays bound that long. The check therefore
/// runs alone, in this test binary re-executed with one test thread and no other test.
// r[verify molten.testing.reliability_harness_port_lanes]
#[test]
fn a_claimed_port_cannot_be_claimed_again_until_its_claim_drops() {
    if std::env::var_os(ALONE_ENV).is_some() {
        claim_and_release();
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
        .args(["--exact", ALONE_TEST, "--nocapture", "--test-threads", "1"])
        .env(ALONE_ENV, "1")
        .stdin(std::process::Stdio::null())
        .output()
        .expect("check process");
    let (stdout, stderr) = (String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(output.status.success(), "check process failed:\n{stdout}\n{stderr}");
    assert!(stdout.contains("test result: ok. 1 passed"), "check process ran no check:\n{stdout}");
}

/// A real cluster's ports are distinct candidates and held against a second claim; a cluster among
/// isolated ports frees its port when its claims drop.
fn claim_and_release() {
    let range = std::fs::read_to_string(EPHEMERAL_RANGE).expect("ephemeral range");
    let (sockets, claims) = reserve_sockets().expect("cluster ports");
    let ports = numbers_of(&sockets);
    assert_eq!(ports.len(), super::cohort::NODES.len() * PORTS_PER_NODE, "distinct across both protocols");
    let allowed = candidates(&range).expect("candidates").into_iter().collect::<std::collections::BTreeSet<_>>();
    assert!(ports.is_subset(&allowed), "outside the ephemeral range: {ports:?}");
    let held = *ports.first().expect("a port");
    assert!(claim(held).expect("claim attempt").is_none(), "a second cluster cannot claim a held port");
    drop(claims);
    // No cluster can be handed an isolated port between the drop and the claim below.
    let isolated = isolated(&range);
    let (sockets, claims) = reserve_among(&isolated, next_start(isolated.len())).expect("isolated cluster ports");
    let first = *numbers_of(&sockets).first().expect("a port");
    assert!(claim(first).expect("claim attempt").is_none(), "a second cluster cannot claim a held port");
    drop(claims);
    assert!(claim(first).expect("claim attempt").is_some(), "a dropped claim frees the port");
}

// r[verify molten.testing.reliability_harness_port_lanes]
#[test]
fn a_reservation_is_never_handed_a_port_another_cluster_holds() {
    let isolated = isolated(&std::fs::read_to_string(EPHEMERAL_RANGE).expect("ephemeral range"));
    let (sockets, _claims) = reserve_among(&isolated, next_start(isolated.len())).expect("isolated cluster ports");
    let held = numbers_of(&sockets).into_iter().collect::<Vec<_>>();
    for start in 0..held.len() {
        assert!(reserve_among(&held, start).is_err(), "every candidate is held; scan from {start}");
    }
}

// r[verify molten.testing.reliability_harness_port_lanes]
#[test]
fn a_cluster_reserved_after_another_dropped_its_claims_is_handed_none_it_released() {
    let (first, claims) = reserve_sockets().expect("cluster ports");
    drop(claims);
    let (second, _claims) = reserve_sockets().expect("cluster ports");
    let (released, handed) = (numbers_of(&first), numbers_of(&second));
    assert!(released.is_disjoint(&handed), "released {released:?}, handed {handed:?}");
}

// r[verify molten.testing.reliability_harness_port_lanes]
#[test]
fn concurrent_clusters_of_one_process_are_never_handed_a_port_another_released() {
    const THREADS: usize = 4;
    let barrier = std::sync::Barrier::new(THREADS);
    let reserve_four = || {
        barrier.wait();
        (0..4).flat_map(|_| numbers_of(&reserve_sockets().expect("cluster ports").0)).collect::<Vec<_>>()
    };
    let handed = std::thread::scope(|scope| {
        let threads = (0..THREADS).map(|_| scope.spawn(reserve_four)).collect::<Vec<_>>();
        threads.into_iter().flat_map(|thread| thread.join().expect("reserving thread")).collect::<Vec<_>>()
    });
    let distinct = handed.iter().collect::<std::collections::BTreeSet<_>>();
    assert_eq!(distinct.len(), handed.len(), "a port was handed to two clusters: {handed:?}");
}
