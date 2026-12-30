//! Collaboration scope shell: canonical metadata, real authority, committed application adapter.
mod admission;
mod application;
mod codec;

use self::admission::authority;
use self::admission::binding;
use self::admission::manifest;
#[cfg(test)]
use self::admission::manifesttests;
use self::application::replay;
use self::application::runtime;
use self::application::storage;
use self::application::store;
use self::codec::canonical;
use self::codec::command;
use self::codec::decode;
use self::codec::projection;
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

pub use authority::*;
pub use binding::*;
pub use canonical::*;
pub use command::*;
pub use decode::*;
pub use manifest::*;
pub use molten_core::collaboration_scope::*;
pub use projection::*;
pub use replay::*;
pub use runtime::*;
pub use store::*;

pub use self::native::callback::*;
