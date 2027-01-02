//! Bounded public registry over the existing scoped live replica.
mod operator;
#[path = "host.rs"]
mod runner;
mod setup;

pub mod profiles;
pub mod recipe;

mod runner_facade {
    pub use super::operator::access::Authorization;
    pub use super::operator::lifecycle::command;
    pub use super::operator::transportkey::install_transport_key;
    pub use super::runner::diagnostics::HostObservation;
    pub use super::runner::leader::PeerProbe;
    pub use super::runner::runtime::Host;
    pub use super::runner::runtime::HostAdmission;
}

mod setup_consensus_facade {
    pub use super::setup::consensus::Group;
    pub use super::setup::consensus::Membership;
    pub use super::setup::consensus::Replica;
    pub use super::setup::decoder::Configuration;
    pub use super::setup::decoder::Durability;
    pub use super::setup::decoder::Time;
}

mod setup_launch_facade {
    pub use super::setup::launch::PortBinding;
    pub use super::setup::launch::Startup;
    pub use super::setup::launch::start;
    pub use super::setup::network::Peer;
    pub use super::setup::network::Transport;
    pub use super::setup::registry::Catalog;
    pub use super::setup::registry::CatalogAdmission;
}

pub use self::runner_facade::*;
pub use self::setup_consensus_facade::*;
pub use self::setup_launch_facade::*;

// The harness claims ports through Linux abstract Unix sockets and reads the kernel's ephemeral
// range.
#[cfg(all(test, target_os = "linux"))]
mod harness;
#[cfg(test)]
mod tests;
