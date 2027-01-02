//! Thin `std` Preserves bridge, canonical codec rail, and `preserves::IOValue` interop for Aspen.
//!
//! Canonical packed encoding, strict decoding, identity derivation, and traversal live in the
//! `#![no_std]` kernel [`molten_preserves_core`]. This shell crate provides text syntax,
//! `preserves::IOValue` conversion, and boundary-schema validation without depending on root
//! `molten`.

#![register_tool(octet)]
#![forbid(unsafe_code)]
#![feature(register_tool)]

type IoValue = preserves::IOValue;
type Value<T> = preserves::Value<T>;
type Failure = molten_node_host::error::Failure;
type Result<T> = molten_node_host::error::Result<T>;
type ViewError = molten_preserves_core::view::ViewError;

/// The schema-id constants live in the `no_std` kernel; every `preserves_rail::*_SCHEMA` path
/// resolves through this re-export.
pub use molten_preserves_core::schema::*;
pub use molten_preserves_core::view::FieldLabel;
pub use molten_preserves_core::view::RecordField;

mod bounded;
mod bridge;
mod builders;
mod encoding;
mod fields;
mod guards;
#[path = "envelope/mod.rs"]
pub mod kamacite_v2;
mod probe;
mod schemas;
mod toolkit;

pub mod packed_bounds {
    pub use crate::bridge::bounds::*;
}
pub use self::builders::*;
pub use self::encoding::*;
pub use self::fields::*;
use self::guards::*;
pub use self::probe::*;
pub use self::schemas::*;
pub use self::toolkit::*;

#[cfg(test)]
mod tests;
