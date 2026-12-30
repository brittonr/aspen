//! Content-addressed artifact registry, identity receipts, dependency graph/closure/impact,
//! name views, and release snapshots for Aspen.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

mod bounds;
mod core;
#[path = "release/mod.rs"]
mod publish;
mod registry;

use self::bounds::*;
use self::core::attestation::*;
pub use self::core::blobs::*;
use self::core::codec::*;
use self::core::fingerprint::*;
pub use self::core::ingest::*;
use self::core::storage::*;
pub use self::core::types::*;
pub use self::publish::aliases::*;
use self::publish::checks::*;
use self::publish::links::*;
pub use self::publish::snapshots::*;
use self::publish::validation::*;
pub use self::registry::graph::*;
pub use self::registry::impact::*;
pub use self::registry::receipts::*;
pub use self::registry::records::*;
pub use self::registry::views::*;

#[cfg(test)]
mod tests;
