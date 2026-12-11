//! The read-only agent (MCP) console over the catalog: request values and parsing, the
//! read-only tool allow-list, argument parsing and tool routing to a catalog [`Route`], and the
//! response and receipt of every answered, refused, or failed call. The `molten` shell
//! (`src/inventory_api/mod.rs`) runs each route against its stores.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod argv;
mod intake;
mod reply;
mod steer;

pub use intake::Receipt;
pub use intake::Request;
pub use intake::mcp_request_value;
pub use intake::parse_mcp_receipt;
pub use intake::parse_mcp_request;
pub use intake::summary;
pub use reply::Answer;
pub use reply::Call;
pub use reply::answer;
pub use reply::fail;
pub use reply::refuse;
pub use steer::Route;
pub use steer::route;

pub const READ_ONLY_TOOLS: &[&str] = &[
    "catalog.list",
    "catalog.view",
    "catalog.search",
    "catalog.deps",
    "catalog.dependents",
    "catalog.short_id",
    "list_artifacts",
    "view_artifact",
    "search_artifacts",
    "search_by_schema",
    "search_by_effect",
    "list_dependencies",
    "list_dependents",
    "view_receipts",
    "show_receipt",
    "search_receipts",
    "view_transcript",
    "search_transcripts",
    "impact_query",
    "explain_evidence",
    "show_release_snapshot",
    "list_upgrade_sessions",
    "list_provenance",
    "search_provenance",
    "search_retention_gc",
    "search_replay_evidence",
    "catalog.chunk_store",
    "search_chunk_store",
    "short_id_resolve",
];

/// The surface name in console denials.
const MCP: &str = "catalog MCP";

const MAX_ARGS: usize = 512;
const MAX_REFS: usize = 4096;
const MAX_FILTERS: usize = 512;

const _: () = assert!(MAX_ARGS <= 10_000);
const _: () = assert!(MAX_REFS <= 100_000);
const _: () = assert!(MAX_FILTERS <= 10_000);

/// Whether `tool` is on the read-only allow-list.
pub fn is_read_only(tool: &str) -> bool {
    READ_ONLY_TOOLS.contains(&tool)
}
