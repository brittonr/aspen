//! Canonical encoding and reading of the service records.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod decode;
mod encode;
mod receipts;
mod shape;

pub use decode::*;
pub use encode::*;
pub use receipts::*;
