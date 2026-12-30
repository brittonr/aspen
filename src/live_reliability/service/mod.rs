//! Bounded public registry over the existing scoped live replica.
mod operator;
#[path = "host.rs"]
mod runner;
mod setup;

pub mod profiles;
pub mod recipe;

pub use self::operator::access::Authorization;
pub use self::operator::lifecycle::command;
pub use self::operator::transportkey::install_transport_key;
pub use self::runner::diagnostics::HostObservation;
pub use self::runner::leader::PeerProbe;
pub use self::runner::runtime::Host;
pub use self::runner::runtime::HostAdmission;
pub use self::setup::consensus::Group;
pub use self::setup::consensus::Membership;
pub use self::setup::consensus::Replica;
pub use self::setup::decoder::Configuration;
pub use self::setup::decoder::Durability;
pub use self::setup::decoder::Time;
pub use self::setup::launch::PortBinding;
pub use self::setup::launch::Startup;
pub use self::setup::launch::start;
pub use self::setup::network::Peer;
pub use self::setup::network::Transport;
pub use self::setup::registry::Registry;
pub use self::setup::registry::RegistryAdmission;

// The harness claims ports through Linux abstract Unix sockets and reads the kernel's ephemeral
// range.
#[cfg(all(test, target_os = "linux"))]
mod harness;
#[cfg(test)]
mod tests;
