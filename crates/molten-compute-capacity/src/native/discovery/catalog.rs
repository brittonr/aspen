//! Pure projection from [`super::HostAcceleratorInventory`] into Kiln-compatible
//! `molten.compute.offer.v1` GRES JSON documents.
//!
//! Field names, enum snake_case wire tags, validation bounds, and byte limits match Kiln's strict
//! `#[serde(deny_unknown_fields)]` `ComputeOfferV1` parsers in `kiln-adapter-herdr` and
//! `kiln-adapter-lattice`.

mod bounds;
mod classify;
mod graph;
mod render;
mod types;
mod wire;

pub use bounds::*;
pub use graph::*;
pub use render::*;
pub use types::*;
