type IoValue = preserves::IOValue;
type Value<T> = preserves::Value<T>;
type MoltenError = crate::failures::Failure;
type Result<T> = crate::failures::Result<T>;

/// The schema-id constants live in the `no_std` kernel; every `preserves_rail::*_SCHEMA` path
/// resolves through this re-export.
pub use molten_preserves_core::schema::*;

#[path = "parts/rail/p003/body.rs"]
mod builders;
#[path = "parts/rail/p001/body.rs"]
mod encoding;
#[path = "rail/fields.rs"]
mod fields;
#[path = "rail/inspection.rs"]
mod inspection;
#[path = "parts/rail/p008/body.rs"]
mod scan;
#[path = "parts/rail/p005/body.rs"]
mod schemas;
#[path = "parts/rail/p004/body.rs"]
mod toolkit;
#[path = "rail/validation.rs"]
mod validation;

pub use self::builders::*;
pub use self::encoding::*;
pub use self::fields::*;
pub use self::inspection::*;
pub use self::scan::*;
pub use self::schemas::*;
pub use self::toolkit::*;
use self::validation::*;

// The thin `std` bridge between the `molten-preserves-core` kernel and `preserves::IOValue`.
#[path = "bridge/refs.rs"]
mod identity_bridge;
#[path = "bridge/bounds.rs"]
pub mod packed_bounds;
#[path = "bridge/scan.rs"]
mod scan_bridge;
#[path = "bridge/encode.rs"]
mod stream_bridge;
#[path = "bridge/values.rs"]
mod value_bridge;

#[cfg(test)]
#[path = "rail/tests/mod.rs"]
mod tests;

#[cfg(test)]
#[path = "bridge/tests/buildparity.rs"]
mod builder_parity;
#[cfg(test)]
#[path = "bridge/tests/denials.rs"]
mod denial_tests;
#[cfg(test)]
#[path = "bridge/tests/differential.rs"]
mod differential_tests;
#[cfg(test)]
#[path = "bridge/tests/throughput.rs"]
mod encoding_throughput;
#[cfg(test)]
#[path = "bridge/tests/viewparity.rs"]
mod reader_parity;
