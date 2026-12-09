//! Extension contracts: hostcall descriptors and conformance, fail-closed negotiation, and upgrade
//! compatibility.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod accord;
pub mod decode;
pub mod drift;
pub mod forge;
mod span;
pub mod terms;
