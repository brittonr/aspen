//! Schema-tagged durable Preserves cell storage, Redb index transactions,
//! receipts, compatibility loads, and migrations for Aspen.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

#[path = "payload.rs"]
mod body;
#[path = "ops/codec.rs"]
mod codec;
#[path = "ops/effects.rs"]
mod effects;
mod get;
#[path = "ops/inputs.rs"]
mod inputs;
mod lazy;
#[path = "ops/receipts.rs"]
mod receipts;
#[path = "ops/recipes.rs"]
mod recipes;
mod staging;
mod types;
#[path = "migrate.rs"]
mod upgrade;
#[path = "put.rs"]
mod write;

pub mod floating_migration {
    pub use crate::staging::*;
}

use self::body::*;
use self::codec::*;
use self::effects::*;
pub use self::get::*;
use self::inputs::*;
pub use self::lazy::*;
pub use self::receipts::*;
pub use self::recipes::*;
pub use self::staging::*;
pub use self::types::*;
pub use self::upgrade::*;
pub use self::write::*;

#[cfg(test)]
mod tests;
