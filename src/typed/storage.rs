#[path = "storage/core/codec.rs"]
mod codec;
#[path = "storage/core/effects.rs"]
mod effects;
#[path = "storage/ops/get.rs"]
mod get;
#[path = "storage/core/inputs.rs"]
mod inputs;
#[path = "storage/ops/lazy.rs"]
mod lazy;
#[path = "storage/ops/migrate.rs"]
mod migrate;
#[path = "storage/core/payload.rs"]
mod payload;
#[path = "storage/ops/put.rs"]
mod put;
#[path = "storage/core/receipts.rs"]
mod receipts;
#[path = "storage/ops/recipes.rs"]
mod recipes;
#[path = "storage/core/types.rs"]
mod types;

use self::codec::*;
use self::effects::*;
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
#[path = "storage/tests/mod.rs"]
mod tests;
