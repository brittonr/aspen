//! Collaboration scope shell: canonical metadata, real authority, committed application adapter.
mod admission;
mod application;
mod codec;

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

pub use self::admission::authority::*;
pub use self::admission::binding::*;
pub use self::admission::manifest::*;
pub use self::application::replay::*;
pub use self::application::runtime::*;
pub use self::application::store::*;
pub use self::codec::canonical::*;
pub use self::codec::command::*;
pub use self::codec::decode::*;
pub use self::codec::projection::*;
pub use self::native::callback::*;
