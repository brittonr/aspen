//! Local artifact catalog (`molten_catalog_upgrades_core::inventory`): query, result, receipt,
//! summary, view, short-id and chunk-store values; filter validation and matching; receipt
//! parsing and operator summaries; the classification labels of artifacts whose parsers are
//! kernel-reachable; and the read-only agent console ([`console`]): request, response and receipt
//! values, argument parsing, and tool routing.
//!
//! The `molten` shell (`src/inventory/`) owns the registry, ledger and chunk-store walks, payload
//! reads and redaction, rendered text scans, the classification table and its shell-only probes
//! (artifact, transcript, release and operator dogfood records), and the `IOValue` bridges. Values
//! that hold a canonical value are generic over it (`PackedValue` here, `IOValue` in the shell).
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod console;
mod fields;
mod records;
mod scope;
mod tagging;

#[cfg(test)]
mod tests;

mod validation {
    pub use super::fields::validate_non_empty;
    pub use super::fields::validate_ref;
    pub use super::fields::validate_refs;
}

mod constants {
    pub const TOOL_VERSION: &str = "local-artifact-catalog-v1";
    pub const DEFAULT_SHORT_ID_MIN_LENGTH: usize = 8;

    pub const MAX_CATALOG_ITEMS: usize = 100_000;
    pub const MAX_CATALOG_REFS: usize = 4096;
    pub const MAX_CATALOG_CHECKS: usize = 128;

    const _: () = assert!(DEFAULT_SHORT_ID_MIN_LENGTH <= 64);
    const _: () = assert!(MAX_CATALOG_ITEMS <= 1_000_000);
    const _: () = assert!(MAX_CATALOG_REFS <= 100_000);
    const _: () = assert!(MAX_CATALOG_CHECKS <= 1_000);
}

pub use self::constants::*;
pub use self::records::*;
pub use self::scope::*;
pub use self::tagging::*;
pub use self::validation::*;
