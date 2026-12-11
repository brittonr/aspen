//! Bounded public registry over the existing scoped live replica.
mod host;
mod operator;
mod setup;

use self::host::diagnostics;
use self::host::leader;
use self::host::probe;
use self::host::runtime;
use self::host::session;
use self::operator::access;
use self::operator::control;
use self::operator::lifecycle;
use self::operator::transportkey;
use self::setup::consensus;
use self::setup::decoder;
use self::setup::launch;
use self::setup::network;
use self::setup::registry;
use self::setup::snapshot;
pub mod profiles;
pub mod recipe;

pub use access::Authorization;
pub use consensus::Group;
pub use consensus::Membership;
pub use consensus::Replica;
pub use decoder::Configuration;
pub use decoder::Durability;
pub use decoder::Time;
pub use diagnostics::HostObservation;
pub use launch::PortBinding;
pub use launch::Startup;
pub use launch::start;
pub use leader::PeerProbe;
pub use lifecycle::command;
pub use network::Peer;
pub use network::Transport;
pub use registry::Registry;
pub use registry::RegistryAdmission;
pub use runtime::Host;
pub use runtime::HostAdmission;
pub use transportkey::install_transport_key;

// The harness claims ports through Linux abstract Unix sockets and reads the kernel's ephemeral
// range.
#[cfg(all(test, target_os = "linux"))]
mod harness;
#[cfg(test)]
mod tests;
