//! Loopback ports a test holds for its whole life: a reliability harness cluster's node sockets, a
//! client endpoint's fixed address, or an address every connection to is refused.
//!
//! A port the OS assigned and the test then released can be assigned again to any socket of the
//! test run before the component under test binds it, and a released port another socket takes is
//! no longer closed. The kernel never assigns a port outside its ephemeral range to a socket bound
//! to port 0 or auto-bound on connect, so every port is chosen outside that range. A claim, an
//! abstract Unix socket named after the port, keeps concurrent claimants apart on every loopback
//! address; the kernel drops it when the claimant drops it or its process exits, however it exits.
//! Each reservation of a process starts its scan in its own lane of candidates, so concurrent
//! reservations of one process (the threads of `cargo test`) start apart and none is handed the
//! ports another reservation of the process just released.

use std::os::linux::net::SocketAddrExt as _;

/// The kernel's ephemeral port range: two decimal bounds, inclusive.
const EPHEMERAL_RANGE: &str = "/proc/sys/net/ipv4/ip_local_port_range";
/// The lowest port a reservation considers, above the registered ports host services commonly hold.
const CANDIDATE_FLOOR: u16 = 10_000;
/// The harness's original claim names: test binaries built before the claims moved here still run
/// beside this one on a shared host and claim from the same candidates, so the names must match.
const CLAIM_PREFIX: &str = "molten-reliability-harness-port-";
/// Spreads the first candidate of concurrent test processes across the candidate ports.
const START_STRIDE: usize = 7_919;
/// Candidates between the first candidates of consecutive reservations of one process: room for a
/// reservation's ports and the ports held elsewhere that its scan skips.
const LANE: usize = 64;

/// Reservations this process has started; each starts its scan one lane after the previous one.
static RESERVATIONS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Claims on reserved ports; dropping them releases the ports.
pub(crate) struct PortClaims {
    _claims: Vec<std::os::unix::net::UnixListener>,
}

/// A claimed address with a TCP socket bound to it that never listens: while it is held, nothing
/// else can bind the address over TCP and every TCP connection to it is refused.
pub(crate) struct ClosedAddress {
    pub address: std::net::SocketAddr,
    _bound: rustix::fd::OwnedFd,
    _claim: std::os::unix::net::UnixListener,
}

/// One port's claim and the TCP socket its probe bound, which never listens.
struct Claim {
    name: std::os::unix::net::UnixListener,
    tcp: rustix::fd::OwnedFd,
}

/// Claim `count` distinct ports for use on `host`. Each lies outside the ephemeral range, carries
/// the returned claim, and was free on `host` over both TCP and UDP when claimed. A claim covers
/// the port on every loopback address.
// r[impl molten.testing.reliability_harness_port_lanes]
pub(crate) fn claim_ports(host: std::net::Ipv4Addr, count: usize) -> std::io::Result<(Vec<u16>, PortClaims)> {
    let (ports, claims) = reserve(host, count)?;
    let names = claims.into_iter().map(|claim| claim.name).collect();
    Ok((ports, PortClaims { _claims: names }))
}

/// One claimed address on `host`, for a component to bind later.
// r[impl molten.testing.claimed_loopback_addresses]
pub(crate) fn claim_address(host: std::net::Ipv4Addr) -> std::io::Result<(std::net::SocketAddr, PortClaims)> {
    let (ports, claims) = claim_ports(host, 1)?;
    let port = ports.first().copied().ok_or_else(|| invalid("no port claimed"))?;
    Ok((std::net::SocketAddr::from((host, port)), claims))
}

/// One claimed address on `host` that refuses every TCP connection while the result is held. It
/// keeps the socket its probe bound, so no other socket can take the address in between.
// r[impl molten.testing.claimed_loopback_addresses]
pub(crate) fn closed_address(host: std::net::Ipv4Addr) -> std::io::Result<ClosedAddress> {
    let (ports, claims) = reserve(host, 1)?;
    let (Some(port), Some(claim)) = (ports.first().copied(), claims.into_iter().next()) else {
        return Err(invalid("no port claimed"));
    };
    Ok(ClosedAddress {
        address: std::net::SocketAddr::from((host, port)),
        _bound: claim.tcp,
        _claim: claim.name,
    })
}

fn reserve(host: std::net::Ipv4Addr, count: usize) -> std::io::Result<(Vec<u16>, Vec<Claim>)> {
    let candidates = candidates(&std::fs::read_to_string(EPHEMERAL_RANGE)?)?;
    reserve_among(host, &candidates, ScanWindow {
        start: next_start(candidates.len()),
        count,
    })
}

struct ScanWindow {
    start: usize,
    count: usize,
}

/// The index of `count` candidates at which this process's next reservation starts: the process's
/// own offset, then one lane per reservation the process started before it. Lanes repeat only after
/// `count / LANE` reservations of one process.
fn next_start(count: usize) -> usize {
    let process = usize::try_from(std::process::id()).unwrap_or_default();
    let reservation = RESERVATIONS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let process_slot = process.wrapping_mul(START_STRIDE).checked_rem(count).unwrap_or_default();
    let lane = reservation.wrapping_mul(LANE).checked_rem(count).unwrap_or_default();
    process_slot.wrapping_add(lane).checked_rem(count).unwrap_or_default()
}

/// Claim `window.count` ports among `candidates` for `host`, scanning once around them from index
/// `window.start`.
fn reserve_among(
    host: std::net::Ipv4Addr,
    candidates: &[u16],
    window: ScanWindow,
) -> std::io::Result<(Vec<u16>, Vec<Claim>)> {
    let ScanWindow { start, count } = window;
    let mut ports = Vec::with_capacity(count);
    let mut claims = Vec::with_capacity(count);
    for port in candidates.iter().cycle().skip(start).take(candidates.len()).copied() {
        if ports.len() == count {
            break;
        }
        if let Some(claim) = claim(host, port)? {
            ports.push(port);
            claims.push(claim);
        }
    }
    if ports.len() < count {
        return Err(invalid("no free loopback port outside the ephemeral range"));
    }
    Ok((ports, claims))
}

/// The ports at or above the floor that lie outside the ephemeral range named by `range`.
fn candidates(range: &str) -> std::io::Result<Vec<u16>> {
    outside(range, CANDIDATE_FLOOR..=u16::MAX)
}

/// The ports among `ports` that lie outside the ephemeral range named by `range`.
fn outside(range: &str, ports: std::ops::RangeInclusive<u16>) -> std::io::Result<Vec<u16>> {
    let malformed = || invalid("malformed kernel ephemeral port range");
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
        return Err(invalid("the ephemeral range leaves no test port"));
    }
    Ok(ports)
}

/// Claim `port` for use on `host`, or `None` when another claimant holds it or any socket holds it
/// on `host` over TCP or UDP, including one bound to the wildcard address. The UDP probe closes at
/// once; the TCP probe is a bound socket that never listens, returned with the claim.
fn claim(host: std::net::Ipv4Addr, port: u16) -> std::io::Result<Option<Claim>> {
    let name = std::os::unix::net::SocketAddr::from_abstract_name(format!("{CLAIM_PREFIX}{port}"))?;
    let Ok(name) = std::os::unix::net::UnixListener::bind_addr(&name) else {
        return Ok(None);
    };
    let address = std::net::SocketAddrV4::new(host, port);
    let Some(tcp) = bound_tcp(address) else {
        return Ok(None);
    };
    Ok(std::net::UdpSocket::bind(address).is_ok().then_some(Claim { name, tcp }))
}

/// A close-on-exec TCP socket bound to `address` without `SO_REUSEADDR` that never listens, or
/// `None` when any socket holds the address.
fn bound_tcp(address: std::net::SocketAddrV4) -> Option<rustix::fd::OwnedFd> {
    let socket = rustix::net::socket_with(
        rustix::net::AddressFamily::INET,
        rustix::net::SocketType::STREAM,
        rustix::net::SocketFlags::CLOEXEC,
        None,
    )
    .ok()?;
    rustix::net::bind(&socket, &address).ok()?;
    Some(socket)
}

fn invalid(message: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::AddrNotAvailable, message)
}

#[cfg(test)]
mod tests;
