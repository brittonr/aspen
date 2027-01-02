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

mod facade {
    pub use super::app::replay::*;
    pub use super::app::runtime::*;
    pub use super::app::store::*;
    pub use super::codec::canonical::*;
    pub use super::codec::command::*;
    pub use super::codec::decode::*;
    pub use super::codec::projection::*;
    pub use super::gating::authority::*;
    pub use super::gating::binding::*;
    pub use super::gating::manifest::*;
    pub use super::native::hook::*;
}

pub use self::facade::*;
