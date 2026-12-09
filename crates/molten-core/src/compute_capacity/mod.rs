//! Deterministic compute offers and reservation decisions. Effects, clocks and storage belong to
//! the caller.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod admission;
mod booking;
mod model;
mod report;
mod teardown;

pub use admission::*;
pub use booking::*;
pub use model::*;
pub use report::*;
pub use teardown::*;

pub const OFFER_SCHEMA: &str = "molten.compute.offer.v1";
pub const RESERVATION_SCHEMA: &str = "molten.compute.reservation.v1";
pub const MAX_ITEMS: usize = 128;
pub const MAX_TEXT: usize = 256;

fn valid_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= MAX_TEXT && !value.bytes().any(|byte| byte.is_ascii_control())
}

fn bounded_unique<'a>(ids: impl IntoIterator<Item = &'a str>) -> bool {
    let mut seen = alloc::collections::BTreeSet::new();
    for id in ids {
        if !valid_id(id) || !seen.insert(id) || seen.len() > MAX_ITEMS {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests;
