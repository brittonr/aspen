//! Canonical Preserves projection for the pure fabric contracts.
//!
//! The in-memory models and validation laws live in `molten-core`. This module
//! assigns canonical Preserves schemas and BLAKE3 refs without performing I/O;
//! adapter shells decide whether and where admitted artifacts are persisted.

#[cfg(test)]
mod audit;
mod canonical;
mod continuity;
#[cfg(test)]
mod continuity_tests;
mod encode;
mod port;
#[cfg(test)]
mod tests;

pub use molten_core::fabric::*;
#[cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "fabric application modules share one typed external capability error vocabulary"
    )
)]
pub use port::*;

pub use self::canonical::*;
pub use self::continuity::*;
