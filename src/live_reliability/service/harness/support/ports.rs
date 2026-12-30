//! Loopback ports for every node: its public TCP endpoint and its Iroh listener and client UDP
//! sockets, distinct across both protocols and owned by the cluster for its whole life. The ports
//! and their claims come from `test_loopback`, which every library test that needs a loopback port
//! another socket must not take shares.

/// Every node binds its public endpoint, its Iroh listener and its Iroh client.
const PORTS_PER_NODE: usize = 3;

/// One node's addresses.
pub(in super::super) struct Sockets {
    pub endpoint: std::net::SocketAddr,
    pub bind: std::net::SocketAddr,
    pub client: std::net::SocketAddr,
}

/// Choose and claim every node's public TCP endpoint and Iroh listener/client UDP ports. Each port
/// lies outside the ephemeral range, carries this cluster's claim, and was free on both protocols
/// when claimed.
// r[impl molten.testing.reliability_harness_port_lanes]
pub(in super::super) fn reserve_sockets() -> crate::failures::Result<(Vec<Sockets>, crate::test_loopback::PortClaims)> {
    let wanted = super::super::support::cohort::NODES.len() * PORTS_PER_NODE;
    let (ports, claims) = crate::test_loopback::claim_ports(std::net::Ipv4Addr::LOCALHOST, wanted)
        .map_err(crate::failures::Failure::from)?;
    Ok((sockets(&ports), claims))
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
