// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.
#![cfg_attr(not(test), feature(prelude_import))]
#![cfg_attr(not(test), allow(internal_features))]

//! Pure runtime dataspace kernel for Aspen.
//!
//! The crate owns the runtime spine the `molten` shell (`src/runtime/`) re-exports:
//!
//! - `value`: `RuntimeValue`, a canonical packed Preserves value with its bytes and identity;
//! - `turn`: steps, staged turn actions, committed records, events and closed turn causes;
//! - `dataspace`: the dataspace state machine (turn commit and rollback, facets, recorded clock and
//!   random effects, snapshot restore and strict decode, service demand, local routing);
//! - `predicates`: bounded predicates with canonical receipts;
//! - `envelope`: envelopes and their checked actor, capability and evidence wrappers;
//! - `spine`: contract selection, Basalt UCAN authority receipts and policy gates;
//! - `admission`: capability admission bound to `RuntimeValue`;
//! - `boundary` and `error`: typed denials the shell maps back to its `Failure`.
//!
//! It links no Tokio, Redb, Iroh, Syndicate, clock, entropy, filesystem or network code. Canonical
//! bytes and BLAKE3 identities are byte-identical to the shell's before extraction. Text
//! rendering, tracing, the Syndicate reference harness and the vat fixtures stay in the shell.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]

extern crate alloc;

#[cfg(not(test))]
#[allow(
    unused_imports,
    reason = "rustc's unused-import analysis does not count type names resolved through the prelude"
)]
mod no_std_prelude {
    pub use alloc::borrow::ToOwned;
    pub use alloc::boxed::Box;
    pub use alloc::format;
    pub use alloc::string::String;
    pub use alloc::string::ToString;
    pub use alloc::vec;
    pub use alloc::vec::Vec;
    pub use core::prelude::rust_2024::*;
}

#[cfg(not(test))]
#[prelude_import]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// Publishes `$target`, a module mounted under a name its items do not repeat, at the path callers
/// use, as the root crate's `compat_module!` facade does.
macro_rules! compat_module {
    ($name:ident, $target:ident) => {
        pub mod $name {
            pub use super::$target::*;
        }
    };
}

#[doc(hidden)]
#[path = "envelope/mod.rs"]
pub mod carrier;
pub mod dataspace;
#[doc(hidden)]
#[path = "value.rs"]
pub mod datum;
#[doc(hidden)]
#[path = "error.rs"]
pub mod denial;
#[doc(hidden)]
#[path = "boundary.rs"]
pub mod fault;
#[doc(hidden)]
#[path = "admission.rs"]
pub mod ingress;
#[doc(hidden)]
#[path = "turn/mod.rs"]
pub mod journal;
mod packed;
pub mod predicates;
pub mod spine;

compat_module!(admission, ingress);
compat_module!(boundary, fault);
compat_module!(envelope, carrier);
compat_module!(error, denial);
compat_module!(turn, journal);
compat_module!(value, datum);

#[cfg(test)]
mod tests;
