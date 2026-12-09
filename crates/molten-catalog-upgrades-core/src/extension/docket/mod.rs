//! Manifest, install, permission, lifecycle, health, removal, upgrade, and host ABI records.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod charter;
pub mod phase;
pub mod setup;
pub mod swap;
pub mod vitals;
