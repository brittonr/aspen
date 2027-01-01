//! C1 Phase 2 live pooled QUIC mesh shell (`molten/mesh-pool/2`), bounded concurrent ingress,
//! and per-scope encrypted signed address hint lookup (`molten-iroh-mesh-relay-v1`).

// r[impl molten.fabric_transport.pooled_multiplexed_mesh]
// r[impl molten.fabric_transport.bounded_concurrent_ingress]
// r[impl molten.fabric_transport.mesh_relay_and_signed_hints]

mod ingress;
mod pool;
mod relay;
mod server;

#[cfg(test)]
mod tests;

pub use self::ingress::*;
pub use self::pool::*;
pub use self::relay::*;
use crate::*;
