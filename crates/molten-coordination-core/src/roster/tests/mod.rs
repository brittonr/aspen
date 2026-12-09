//! Registry kernel tests driven through the pure `PackedValue` functions: proposals and their
//! idempotency, reads, snapshots and recovery, consensus profiles, placement and simulation, the
//! engine registry and its production admission, and the exact denial texts the shell relies on.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod duplicates;
// Configuration-side tests (engine registry, production admission, denial texts, placement,
// profiles) live under `config/`. Test modules are mounted under names their test functions do
// not repeat.
#[path = "config/engine.rs"]
mod backends;
#[path = "config/production.rs"]
mod clearances;
#[path = "snapshots.rs"]
mod durability;
#[path = "config/errors.rs"]
mod errors;
#[path = "config/placement.rs"]
mod layout;
#[path = "reads.rs"]
mod lookups;
mod proposals;
#[path = "config/quintet.rs"]
mod quintet;
mod support;
#[path = "config/profiles.rs"]
mod variants;
#[path = "config/warrants.rs"]
mod warrants;
