//! Collaboration scope shell: canonical metadata, real authority, committed application adapter.
#[path = "application/mod.rs"]
mod app;
mod codec;
#[path = "admission/mod.rs"]
mod gating;

mod native;
pub mod native_runtime {
    pub use super::native::runtime::*;
}

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
#[path = "simulation/indextests.rs"]
mod indextests;
#[cfg(test)]
mod properties;
#[cfg(test)]
mod simulation;
#[cfg(test)]
mod tests;

pub use molten_core::collaboration_scope::*;

pub use self::app::replay::*;
pub use self::app::runtime::*;
pub use self::app::store::*;
pub use self::codec::canonical::*;
pub use self::codec::command::*;
pub use self::codec::decode::*;
pub use self::codec::projection::*;
pub use self::gating::authority::*;
pub use self::gating::binding::*;
pub use self::gating::manifest::*;
pub use self::native::hook::*;
