//! Kernel tests driven directly through the pure functions, without the `molten` shell, Preserves
//! bridges, or storage.
// r[verify molten.resources.no_std_retention_and_resources_kernels]

mod admission;
mod errors;
mod placement;
mod properties;
mod reconcile;
mod records;
mod support;
mod watch;
