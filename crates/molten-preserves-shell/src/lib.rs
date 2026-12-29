//! Thin `std` Preserves bridge, canonical codec rail, and `preserves::IOValue` interop for Aspen.
//!
//! Canonical packed encoding, strict decoding, identity derivation, and traversal live in the
//! `#![no_std]` kernel [`molten_preserves_core`]. This shell crate provides text syntax,
//! `preserves::IOValue` conversion, and boundary-schema validation without depending on root
//! `molten`.

#![forbid(unsafe_code)]
#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

type IoValue = preserves::IOValue;
type Value<T> = preserves::Value<T>;
type MoltenError = molten_node_host::error::Failure;
type Result<T> = molten_node_host::error::Result<T>;

/// The schema-id constants live in the `no_std` kernel; every `preserves_rail::*_SCHEMA` path
/// resolves through this re-export.
pub use molten_preserves_core::schema::*;

mod bounded;
mod bridge;
mod builders;
mod encoding;
mod fields;
mod inspection;
pub mod kamacite_v2;
mod scan;
mod schemas;
mod toolkit;
mod validation;

pub use self::bridge::bounds as packed_bounds;
use self::bridge::encode as stream_bridge;
use self::bridge::refs as identity_bridge;
use self::bridge::scan as scan_bridge;
use self::bridge::values as value_bridge;
pub use self::builders::*;
pub use self::encoding::*;
pub use self::fields::*;
pub use self::inspection::*;
pub use self::scan::*;
pub use self::schemas::*;
pub use self::toolkit::*;
use self::validation::*;

#[cfg(test)]
mod tests;
