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
mod backends;
mod clearances;
mod durability;
mod errors;
mod layout;
mod lookups;
mod proposals;
mod quintet;
mod support;
mod variants;
mod warrants;
