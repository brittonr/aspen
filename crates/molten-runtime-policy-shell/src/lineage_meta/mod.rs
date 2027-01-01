//! Artifact provenance admission.
//!
//! Records, build verification and trust admission live in `molten-evidence-proof-core`; this
//! shell keeps the `preserves::IOValue` signatures and value-carrying types its callers use.

mod ops;
mod types;
mod vocab;

pub use self::ops::*;
pub use self::types::*;
pub use self::vocab::*;

#[cfg(test)]
type IoValue = preserves::IOValue;
#[cfg(test)]
type Result<T> = molten_node_host::error::Result<T>;

#[cfg(test)]
mod tests;
