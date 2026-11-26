//! Registry kernel tests driven through the pure `PackedValue` functions: proposals and their
//! idempotency, reads, snapshots and recovery, consensus profiles, placement and simulation, the
//! engine registry, and the exact denial texts the shell relies on.

mod duplicates;
// Configuration-side tests (engine registry, denial texts, placement, profiles) live under
// `config/`.
#[path = "config/engine.rs"]
mod engine;
#[path = "config/errors.rs"]
mod errors;
#[path = "config/placement.rs"]
mod placement;
#[path = "config/profiles.rs"]
mod profiles;
mod proposals;
mod reads;
mod snapshots;
mod support;
