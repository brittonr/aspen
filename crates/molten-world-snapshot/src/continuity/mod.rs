//! Continuity & Workspace time-travel snapshot binding to `molten-world-commit-v1`, Prolly
//! state roots, and Mantle CAS (BLAKE3 + Bao) blob closures with fail-closed capture and pure
//! restore planning.

mod capture;
mod restore;
#[cfg(test)]
mod tests;

pub use self::capture::*;
pub use self::restore::*;
