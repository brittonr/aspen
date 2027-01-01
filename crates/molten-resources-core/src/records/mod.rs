//! Declarative resource records — canonical identity, metadata, status conditions, owner refs,
//! finalizers, and deletion gates.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod bounds;
mod encode;
mod model;
mod rules;
mod teardown;

pub use bounds::*;
pub use encode::*;
pub use model::*;
use molten_preserves_core::build::*;
pub use rules::*;
pub use teardown::*;

use crate::checks::*;
use crate::codec::*;
use crate::refusal::*;
