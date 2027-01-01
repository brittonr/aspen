//! Wire-to-core admission for nominal authority and artifact references.
//!
//! r[impl molten.authority.nominal_references.wire_boundary]
//! r[impl molten.authority.nominal_references.authority_core]
//! r[impl molten.authority.nominal_references.execution_core]
//! r[impl molten.authority.nominal_references.artifact_core]
//! r[impl molten.authority.nominal_references.evidence_core]
//! r[impl molten.authority.nominal_references.compatibility]

mod bridge;
mod intake;

pub use molten_core::nominal::*;

pub use self::bridge::*;
pub use self::intake::*;
