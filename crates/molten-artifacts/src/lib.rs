//! Content-addressed artifact registry, identity receipts, dependency graph/closure/impact,
//! name views, and release snapshots for Aspen.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

mod bounds;
mod core;
mod registry;
mod release;

use self::bounds::*;
pub use self::core::chunk_store::*;
use self::core::codec::*;
use self::core::identity::*;
pub use self::core::install::*;
use self::core::install_receipts::*;
use self::core::storage::*;
pub use self::core::types::*;
pub use self::registry::graph::*;
pub use self::registry::impact::*;
pub use self::registry::receipts::*;
pub use self::registry::records::*;
pub use self::registry::views::*;
use self::release::checks::*;
use self::release::edges::*;
pub use self::release::pointers::*;
pub use self::release::snapshots::*;
use self::release::validation::*;

#[cfg(test)]
mod tests;
