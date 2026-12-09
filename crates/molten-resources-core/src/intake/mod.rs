//! Admission chain for declarative resource records.
//!
//! Ordered admission phases for resource create, update, status, delete, and reconcile-apply
//! intents, the admission receipt, and status-subresource isolation. The shell owns persistence
//! and side effects.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod encode;
mod isolation;
mod model;
mod phases;

pub use encode::*;
pub use isolation::*;
pub use model::*;
use molten_preserves_core::build::*;
pub use phases::*;

use crate::checks::*;
use crate::codec::*;
