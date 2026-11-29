//! Loopback ports for every node: its public TCP endpoint and its Iroh listener and client UDP
//! sockets, distinct across both protocols and owned by the cluster for its whole life.
//!
//! A port the OS assigned and the harness then released can be assigned again to any socket of the
//! test run before its host binds it, or between a host's exit and its restart. The kernel never
//! assigns a port outside its ephemeral range to a socket bound to port 0 or auto-bound on connect,
//! so every port is chosen outside that range. A claim, an abstract Unix socket named after the
//! port, keeps concurrent clusters apart; the kernel drops it when the cluster drops it or its
//! process exits, however it exits.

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
pub(super) fn reserve_sockets() -> crate::error::Result<(Vec<Sockets>, Claims)> {
    let candidates = candidates(&std::fs::read_to_string(EPHEMERAL_RANGE).map_err(crate::error::Failure::from)?)?;
    let wanted = super::cohort::NODES.len() * PORTS_PER_NODE;
    let process = usize::try_from(std::process::id()).unwrap_or_default();
    let start = process.wrapping_mul(START_STRIDE).checked_rem(candidates.len()).unwrap_or_default();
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
    let ports = (CANDIDATE_FLOOR..=u16::MAX).filter(|port| !ephemeral.contains(port)).collect::<Vec<_>>();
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

#[test]
fn a_claimed_port_cannot_be_claimed_again_until_its_claim_drops() {
    let (sockets, claims) = reserve_sockets().expect("cluster ports");
    let ports = sockets
        .iter()
        .flat_map(|node| [node.endpoint, node.bind, node.client])
        .map(|address| address.port());
    let ports = ports.collect::<std::collections::BTreeSet<_>>();
    assert_eq!(ports.len(), super::cohort::NODES.len() * PORTS_PER_NODE, "distinct across both protocols");
    let range = std::fs::read_to_string(EPHEMERAL_RANGE).expect("ephemeral range");
    let allowed = candidates(&range).expect("candidates").into_iter().collect::<std::collections::BTreeSet<_>>();
    assert!(ports.is_subset(&allowed), "outside the ephemeral range: {ports:?}");
    let first = *ports.first().expect("a port");
    assert!(claim(first).expect("claim attempt").is_none(), "a second cluster cannot claim a held port");
    drop(claims);
    assert!(claim(first).expect("claim attempt").is_some(), "a dropped claim frees the port");
}
