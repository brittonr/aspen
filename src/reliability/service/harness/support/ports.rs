//! OS-assigned loopback ports for every node: its public TCP endpoint and its Iroh listener and
//! client UDP sockets, distinct across both protocols.

const RESERVATION_ATTEMPTS: usize = 64;

/// One node's reserved addresses.
pub(super) struct Sockets {
    pub endpoint: std::net::SocketAddr,
    pub bind: std::net::SocketAddr,
    pub client: std::net::SocketAddr,
}

/// Reserve every node's public TCP endpoint and Iroh listener/client UDP sockets from the OS. All
/// reservations are held until the nine ports are chosen, so they are distinct across both
/// protocols, then released for the hosts to bind.
pub(super) fn reserve_sockets() -> crate::error::Result<Vec<Sockets>> {
    let mut reservation = Reservation::default();
    super::cohort::NODES
        .iter()
        .map(|_| {
            Ok(Sockets {
                endpoint: reservation.reserve(Protocol::Tcp)?,
                bind: reservation.reserve(Protocol::Udp)?,
                client: reservation.reserve(Protocol::Udp)?,
            })
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Protocol {
    Tcp,
    Udp,
}

#[derive(Default)]
struct Reservation {
    ports: std::collections::BTreeSet<u16>,
    tcp: Vec<std::net::TcpListener>,
    udp: Vec<std::net::UdpSocket>,
}

impl Reservation {
    fn reserve(&mut self, protocol: Protocol) -> crate::error::Result<std::net::SocketAddr> {
        let loopback = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, 0));
        for _ in 0..RESERVATION_ATTEMPTS {
            let address = match protocol {
                Protocol::Tcp => self.hold_tcp(loopback)?,
                Protocol::Udp => self.hold_udp(loopback)?,
            };
            if self.ports.insert(address.port()) {
                return Ok(address);
            }
        }
        Err(super::cohort::invalid("no distinct loopback port within the reservation bound"))
    }

    fn hold_tcp(&mut self, loopback: std::net::SocketAddr) -> crate::error::Result<std::net::SocketAddr> {
        let socket = std::net::TcpListener::bind(loopback).map_err(crate::error::Failure::from)?;
        let address = socket.local_addr().map_err(crate::error::Failure::from)?;
        self.tcp.push(socket);
        Ok(address)
    }

    fn hold_udp(&mut self, loopback: std::net::SocketAddr) -> crate::error::Result<std::net::SocketAddr> {
        let socket = std::net::UdpSocket::bind(loopback).map_err(crate::error::Failure::from)?;
        let address = socket.local_addr().map_err(crate::error::Failure::from)?;
        self.udp.push(socket);
        Ok(address)
    }
}
