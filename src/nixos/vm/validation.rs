use super::NIXOS_VM_LEGACY_SHARD_RUN_SCHEMA;
use super::NIXOS_VM_MULTINODE_AGGREGATE_SCHEMA;
use super::NIXOS_VM_SCOPE_DIAGNOSTIC_ONLY;
use super::NIXOS_VM_SCOPE_EXECUTABLE_VM;
use super::NIXOS_VM_SHARD_RUN_SCHEMA;

mod core;
mod shards;

use self::core::codec;
use self::core::evidence;
use self::core::fault_checks;
use self::core::manifest;
use self::core::parse;
use self::core::types;
use self::shards::admission;
use self::shards::observations;
use self::shards::state;
use self::shards::storage_denial;
use self::shards::transport;
#[path = "parts/validation/p009/body.rs"]
mod aggregate;
#[path = "parts/validation/p008/body.rs"]
mod shard_run;

use self::admission::*;
pub use self::aggregate::*;
use self::codec::*;
pub use self::evidence::*;
use self::fault_checks::*;
use self::manifest::*;
use self::observations::*;
use self::parse::*;
pub use self::shard_run::*;
pub use self::state::*;
use self::storage_denial::*;
use self::transport::*;
pub use self::types::*;

#[cfg(test)]
mod tests;
