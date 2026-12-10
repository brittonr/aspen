#[path = "parts/mod/p017/body.rs"]
mod bounds;
#[path = "release/checks.rs"]
mod checks;
#[path = "core/codec.rs"]
mod codec;
#[path = "release/edges.rs"]
mod edges;
#[path = "registry/graph.rs"]
mod graph;
#[path = "core/identity.rs"]
mod identity;
#[path = "registry/impact.rs"]
mod impact;
#[path = "core/install.rs"]
mod install;
#[path = "core/install_receipts.rs"]
mod install_receipts;
#[path = "release/pointers.rs"]
mod pointers;
#[path = "registry/receipts.rs"]
mod receipts;
#[path = "registry/records.rs"]
mod records;
#[path = "release/snapshots.rs"]
mod snapshots;
#[path = "core/storage.rs"]
mod storage;
#[path = "core/types.rs"]
mod types;
#[path = "release/validation.rs"]
mod validation;
#[path = "registry/views.rs"]
mod views;

use self::bounds::*;
use self::checks::*;
use self::codec::*;
use self::edges::*;
pub use self::graph::*;
use self::identity::*;
pub use self::impact::*;
pub use self::install::*;
use self::install_receipts::*;
pub use self::pointers::*;
pub use self::receipts::*;
pub use self::records::*;
pub use self::snapshots::*;
use self::storage::*;
pub use self::types::*;
use self::validation::*;
pub use self::views::*;

#[cfg(test)]
mod tests;
