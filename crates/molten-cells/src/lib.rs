//! Schema-tagged durable Preserves cell storage, Redb index transactions,
//! receipts, compatibility loads, and migrations for Aspen.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

mod codec;
mod effects;
pub mod floating_migration;
mod get;
mod inputs;
mod lazy;
mod migrate;
mod payload;
mod put;
mod receipts;
mod recipes;
mod types;

use self::codec::*;
use self::effects::*;
pub use self::floating_migration::*;
pub use self::get::*;
use self::inputs::*;
pub use self::lazy::*;
pub use self::migrate::*;
use self::payload::*;
pub use self::put::*;
pub use self::receipts::*;
pub use self::recipes::*;
pub use self::types::*;

#[cfg(test)]
mod tests;
