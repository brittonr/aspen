//! Pure `#![no_std]` generic actor URI addressing, Raft-committed placement
//! resolution, `(placement_epoch, incarnation_id)` fencing, and deterministic
//! invocation retry deduplication laws.
//!
//! r[impl molten.addressable_actor.location_transparent_cluster_mesh]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod laws;
mod model;
mod uri;

pub use laws::*;
pub use model::*;
pub use uri::*;
