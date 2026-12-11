//! The shared service-state vocabulary: the single mapping table, the assertion-set projection
//! over it, and service demand admission against dependency assertions.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(crate) mod admission;
pub(crate) mod table;
pub(crate) mod union;
