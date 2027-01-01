//! Pure system-extension manifest, lifecycle, dispatch, and supervision laws.
//!
//! This module contains no code loading, filesystem, network, clock, process,
//! environment, or persistence effects. The outer `molten` crate owns callback
//! invocation and canonical Preserves evidence.

// Module files live in per-topic directories; each module name avoids the words of the items it
// defines.
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[path = "runtime/mod.rs"]
mod driver;
#[path = "generation/mod.rs"]
mod epoch;
mod governance;
mod intake;
mod native_host;
mod routing;
mod stepper;
#[path = "facade/mod.rs"]
mod surface;
mod upgrade;
mod verdicts;
mod vocabulary;

#[cfg(test)]
#[path = "tests/hostingtests.rs"]
mod hostingtests;
#[cfg(test)]
#[path = "tests/incarnationtests/mod.rs"]
mod incarnationtests;
#[cfg(test)]
#[path = "tests/recoverytests.rs"]
mod recoverytests;
#[cfg(test)]
mod tests;

pub use driver::*;
pub use epoch::*;
pub use governance::*;
pub use intake::*;
pub use native_host::*;
pub use routing::*;
pub use stepper::*;
pub use surface::*;
pub use upgrade::*;
pub use verdicts::*;
pub use vocabulary::*;

pub(crate) const MAX_SYSTEM_EXTENSION_ITEMS: usize = 128;
pub(crate) const INITIAL_SYSTEM_EXTENSION_GENERATION: Generation = Generation::new(1);

pub(crate) fn valid_token(value: &str) -> bool {
    crate::fabric::valid_fabric_token(value)
}

pub(crate) fn valid_ref(value: &str) -> bool {
    crate::fabric::valid_blake3_ref(value)
}

pub(crate) fn duplicates<T: Ord>(values: &[T]) -> bool {
    crate::fabric::has_duplicates(values)
}
