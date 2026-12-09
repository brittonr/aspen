//! Retention holds: class profiles, pins, reference indexes, receipts, tombstones, the receipt
//! boundary schema, and the retention evaluation that decides whether an object may be removed.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod anchor;
pub mod frame;
pub mod judge;
pub mod reach;
pub mod standing;
pub mod verdict;
