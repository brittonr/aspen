//! The shared service-state vocabulary: the single mapping table, the assertion-set projection
//! over it, and service demand admission against dependency assertions.

pub(crate) mod admission;
pub(crate) mod table;
pub(crate) mod union;
