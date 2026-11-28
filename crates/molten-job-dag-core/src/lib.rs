// Library builds are `#![no_std]` + `alloc`; the unit-test harness keeps the standard library.
#![cfg_attr(not(test), no_std)]
// The no_std build swaps the standard prelude for `core`'s plus the `alloc` items the standard
// prelude would otherwise provide, so every module keeps one source form under both profiles.
#![cfg_attr(not(test), feature(prelude_import))]
#![cfg_attr(not(test), allow(internal_features))]

//! Pure job DAG kernel for Aspen (`molten::workload`, alias `molten::job_dag`).
//!
//! The crate owns the canonical job DAG model (nodes, edges, output requests) with its builders
//! and parsers, acyclicity and checked port/output-reference routing, ambient-token scanning,
//! deterministic topological planning with its plan, profile and fusion-preview records, the
//! sync/admission/execution request and receipt records, the worker request/result/receipt and
//! schedule-replay records, and remote-execution closure planning and admission.
//!
//! It links no clock, entropy, filesystem, network, Nickel, or `preserves` crate code. Canonical
//! values are `molten-preserves-core` packed values; the record types are generic over their value
//! representation (packed by default) so the `molten` shell can carry the same records as its own
//! values. Three decisions enter through ports: topological order and dependency readiness
//! ([`ordering::DependencyOracle`], bound to Trellis's verified functions in the shell),
//! selected-sequence profile admission ([`graph::SequenceAdmission`], bound to the shell registry
//! whose source text is the profile's signature), and the value-order name of a refused ambient
//! token ([`graph::AmbientTokenOrder`], bound to the shell's `IOValue` walk). Every refusal is a
//! typed [`denial::JobDagError`] that the shell converts with `Failure::from_kernel`.
// r[impl molten.job_dag.no_std_job_dag_kernel]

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

/// `map_values` for a record whose `$value` fields carry the value type `V` and whose `$field`
/// fields do not: the same record with every value converted by `convert`, failing on the first
/// conversion that fails.
macro_rules! revalue {
    ($name:ident { $($field:ident),* $(,)? } values { $($value:ident),* $(,)? }) => {
        impl<V> $name<V> {
            /// The same record carrying its values converted by `convert`.
            pub fn map_values<W, E>(
                self,
                convert: &mut impl FnMut(V) -> core::result::Result<W, E>,
            ) -> core::result::Result<$name<W>, E> {
                Ok($name { $($field: self.$field,)* $($value: convert(self.$value)?,)* })
            }
        }
    };
}

mod codec;
pub mod delegation;
pub mod denial;
pub mod estimates;
pub mod graph;
pub mod intake;
pub mod limits;
pub mod offload;
pub mod ordering;
pub mod outcomes;

#[cfg(test)]
mod tests;
