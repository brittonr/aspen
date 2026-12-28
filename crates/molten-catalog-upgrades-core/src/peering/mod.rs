//! Peer bootstrap negotiation, session lifecycle, bundle handoff, role promotion, and subscription
//! projection kernels.
//!
//! Every decision and canonical value the `molten` peer shell (`src/peering/`) returned before the
//! extraction is built here over `PackedValue`; the shell keeps the `IOValue` bridge and text
//! syntax. Records that carry their canonical value are generic over it (`V = PackedValue`) so the
//! shell republishes them over `IOValue` with `try_map_value`.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod accord;
mod lifecycle;
mod onboarding;
mod roles;
mod wire;

#[cfg(test)]
mod tests;

pub use accord::*;
pub use lifecycle::*;
pub use onboarding::*;
pub use roles::*;
