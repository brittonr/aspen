//! Canonical refs, decisions, and denial messages pinned against the pre-extraction `molten` peer
//! shell: the same inputs, captured from commit `493563368` through the root `IOValue` API
//! (a throwaway `parity_capture/peer.rs` module in the base checkout).
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod accord;
mod feed;
mod lifecycle;
mod refusals;
mod transfer;
