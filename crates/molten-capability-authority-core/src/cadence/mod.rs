//! Operational-grant-only hot-renewal FSM and immutable once-per-start committed-policy
//! production decision.
// r[impl molten.authority.zero_downtime_hot_renewal]

mod lifecycle;
mod origin;

pub use lifecycle::*;
pub use origin::*;
