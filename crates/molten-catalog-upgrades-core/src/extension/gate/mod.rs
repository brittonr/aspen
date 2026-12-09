//! Hostcall admission and receipts: declared refs, extension descriptors, and typed capability
//! grants, with ambient operations denied before side effects.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod probe;
mod screen;
pub mod ticket;
