use super::NIXOS_VM_LEGACY_SHARD_RUN_SCHEMA;
use super::NIXOS_VM_MULTINODE_AGGREGATE_SCHEMA;
use super::NIXOS_VM_SCOPE_DIAGNOSTIC_ONLY;
use super::NIXOS_VM_SCOPE_EXECUTABLE_VM;
use super::NIXOS_VM_SHARD_RUN_SCHEMA;

#[path = "validation/shards/admission.rs"]
mod admission;
#[path = "parts/validation/p009/body.rs"]
mod aggregate;
#[path = "validation/core/codec.rs"]
mod codec;
#[path = "validation/core/evidence.rs"]
mod evidence;
#[path = "validation/core/fault_checks.rs"]
mod fault_checks;
#[path = "validation/core/manifest.rs"]
mod manifest;
#[path = "validation/shards/observations.rs"]
mod observations;
#[path = "validation/core/parse.rs"]
mod parse;
#[path = "parts/validation/p008/body.rs"]
mod shard_run;
#[path = "validation/shards/state.rs"]
mod state;
#[path = "validation/shards/storage_denial.rs"]
mod storage_denial;
#[path = "validation/shards/transport.rs"]
mod transport;
#[path = "validation/core/types.rs"]
mod types;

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
#[path = "validation/tests/mod.rs"]
mod tests;
