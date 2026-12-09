//! Dataspace watch informers — revision cursors, watch events, informer snapshots, and selector
//! authority bounds.
//!
//! Borrows the list/watch/informer idea from Kubernetes but stays in canonical
//! Preserves/capability/replay terms.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod cache;
mod encode;
mod model;
mod stream;

pub use cache::*;
pub use encode::*;
pub use model::*;
use molten_preserves_core::build::*;
pub use stream::*;

use crate::checks::*;
use crate::codec::*;
use crate::refusal::*;

pub const MAX_WATCH_EVENTS: usize = 4096;
pub const MAX_SELECTOR_LABELS: usize = 64;
pub const MAX_SELECTOR_FIELDS: usize = 16;
const _: () = assert!(MAX_WATCH_EVENTS > 0);
