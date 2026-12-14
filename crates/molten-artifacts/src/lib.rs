//! Content-addressed artifact registry, identity receipts, dependency graph/closure/impact,
//! name views, and release snapshots for Aspen.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

#[path = "parts/mod/p017/body.rs"]
mod bounds;
mod core;
mod registry;
mod release;

use self::bounds::*;
use self::checks::*;
pub use self::chunk_store::*;
use self::codec::*;
use self::core::chunk_store;
use self::core::codec;
use self::core::identity;
use self::core::install;
use self::core::install_receipts;
use self::core::storage;
use self::core::types;
use self::edges::*;
pub use self::graph::*;
use self::identity::*;
pub use self::impact::*;
pub use self::install::*;
use self::install_receipts::*;
pub use self::pointers::*;
pub use self::receipts::*;
pub use self::records::*;
use self::registry::graph;
use self::registry::impact;
use self::registry::receipts;
use self::registry::records;
use self::registry::views;
use self::release::checks;
use self::release::edges;
use self::release::pointers;
use self::release::snapshots;
use self::release::validation;
pub use self::snapshots::*;
use self::storage::*;
pub use self::types::*;
use self::validation::*;
pub use self::views::*;

#[cfg(test)]
mod tests;
