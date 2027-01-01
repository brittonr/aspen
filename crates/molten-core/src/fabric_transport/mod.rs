//! Pure transport-port contracts and deterministic session transition laws.
//!
//! This module owns no sockets, executors, clocks, randomness, or simulator
//! runtime. Adapter shells submit explicit commands and observed adapter facts.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[path = "hybrid_pq/mod.rs"]
mod pqwire;
pub mod hybrid_pq {
    pub use super::pqwire::*;
}
mod intake;
mod interprocess;
mod lan;
#[path = "local_unix_peercred/mod.rs"]
mod udsauth;
pub mod local_unix_peercred {
    pub use super::udsauth::*;
}
#[path = "mesh_pool/mod.rs"]
mod mpool;
pub mod mesh_pool {
    pub use super::mpool::*;
}
#[path = "mesh_relay/mod.rs"]
mod mrelay;
pub mod mesh_relay {
    pub use super::mrelay::*;
}
mod model;
mod transition;
mod validation;

mod exports {
    pub use super::hybrid_pq::*;
    pub use super::intake::*;
    pub use super::interprocess::*;
    pub use super::lan::*;
    pub use super::local_unix_peercred::*;
    pub use super::mesh_pool::*;
    pub use super::mesh_relay::*;
    pub use super::model::*;
    pub use super::transition::*;
    pub use super::validation::*;
}

const ADJACENT_PAIR_WIDTH: usize = 2;

mod constants {
    pub const TRANSPORT_PROFILE_SCHEMA: &str = "molten.fabric.transport.profile.v1";
    pub const TRANSPORT_PROTOCOL_SCHEMA: &str = "molten.fabric.transport.protocol.v1";
    pub const TRANSPORT_COMMAND_SCHEMA: &str = "molten.fabric.transport.command.v1";
    pub const TRANSPORT_EVENT_SCHEMA: &str = "molten.fabric.transport.event.v1";
    pub const TRANSPORT_STATUS_SCHEMA: &str = "molten.fabric.transport.status.v1";

    pub const MAX_TRANSPORT_TEXT_BYTES: usize = 256;
    pub const MAX_TRANSPORT_COLLECTION_ITEMS: usize = 4_096;
    const REQUIRED_NON_CLAIM_COUNT: usize = 9;

    pub const REQUIRED_TRANSPORT_NON_CLAIMS: [TransportNonClaim; REQUIRED_NON_CLAIM_COUNT] = [
        TransportNonClaim::NoDurableDelivery,
        TransportNonClaim::NoExactlyOnce,
        TransportNonClaim::NoTransactionalMessaging,
        TransportNonClaim::NoGlobalOrdering,
        TransportNonClaim::NoAutomaticRetry,
        TransportNonClaim::NoMembership,
        TransportNonClaim::NoConsensus,
        TransportNonClaim::NoProtocolCompatibility,
        TransportNonClaim::NoApplicationAuthority,
    ];

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum TransportNonClaim {
        NoDurableDelivery,
        NoExactlyOnce,
        NoTransactionalMessaging,
        NoGlobalOrdering,
        NoAutomaticRetry,
        NoMembership,
        NoConsensus,
        NoProtocolCompatibility,
        NoApplicationAuthority,
    }

    impl TransportNonClaim {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::NoDurableDelivery => "does-not-prove-durable-delivery",
                Self::NoExactlyOnce => "does-not-prove-exactly-once-delivery",
                Self::NoTransactionalMessaging => "does-not-prove-transactional-messaging",
                Self::NoGlobalOrdering => "does-not-prove-global-ordering",
                Self::NoAutomaticRetry => "does-not-provide-automatic-retry-safety",
                Self::NoMembership => "does-not-grant-membership",
                Self::NoConsensus => "does-not-prove-consensus",
                Self::NoProtocolCompatibility => "does-not-prove-protocol-compatibility",
                Self::NoApplicationAuthority => "does-not-grant-application-authority",
            }
        }
    }
}
#[cfg(test)]
mod tests;

pub use constants::*;
pub use exports::*;
