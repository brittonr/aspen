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

pub use fields::validate_non_empty;
pub use fields::validate_ref;
pub use fields::validate_refs;
pub use records::ChunkManifestInput;
pub use records::ChunkStoreStatusInput;
pub use records::PayloadVisibility;
pub use records::QueryResult;
pub use records::QueryValueInput;
pub use records::Receipt;
pub use records::RedactionMode;
pub use records::ShortIdResolution;
pub use records::SubjectOperation;
pub use records::Summary;
pub use records::SummaryValueInput;
pub use records::chunk_manifest_value;
pub use records::chunk_store_query;
pub use records::chunk_store_status_value;
pub use records::finish_query;
pub use records::full_reference;
pub use records::list_query;
pub use records::parse_receipt;
pub use records::query_value;
pub use records::resolve_short_id;
pub use records::search_query;
pub use records::subject_query;
pub use records::summary;
pub use records::summary_value;
pub use records::view_value;
pub use scope::ChunkStoreInput;
pub use scope::Filter;
pub use scope::GraphInput;
pub use scope::ListInput;
pub use scope::SearchInput;
pub use scope::ShortIdInput;
pub use scope::ViewInput;
pub use scope::VisibilityInput;
pub use scope::hidden_set;
pub use scope::matches_filters;
pub use scope::mentions_hidden_ref;
pub use scope::validate_filters;
pub use scope::validate_visibility;
pub use tagging::Labels;
pub use tagging::Probe;
pub use tagging::candidate_labels;
pub use tagging::octet_baseline_labels;
pub use tagging::octet_evidence_labels;
pub use tagging::octet_gate_labels;
pub use tagging::provenance_labels;
pub use tagging::replay_labels;
pub use tagging::retention_artifact_labels;
pub use tagging::retention_execute_audit_labels;
pub use tagging::retention_plan_apply_labels;
pub use tagging::retention_tail_labels;
pub use tagging::upgrade_labels;

pub const TOOL_VERSION: &str = "local-artifact-catalog-v1";
pub const DEFAULT_SHORT_ID_MIN_LENGTH: usize = 8;

pub const MAX_CATALOG_ITEMS: usize = 100_000;
pub const MAX_CATALOG_REFS: usize = 4096;
pub const MAX_CATALOG_CHECKS: usize = 128;

const _: () = assert!(DEFAULT_SHORT_ID_MIN_LENGTH <= 64);
const _: () = assert!(MAX_CATALOG_ITEMS <= 1_000_000);
const _: () = assert!(MAX_CATALOG_REFS <= 100_000);
const _: () = assert!(MAX_CATALOG_CHECKS <= 1_000);
