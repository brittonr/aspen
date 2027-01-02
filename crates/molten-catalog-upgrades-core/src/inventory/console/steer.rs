//! The catalog operation each read-only tool runs, with the inputs its arguments name.

use molten_preserves_core::model::*;

use crate::failure::*;
use crate::inventory::console::argv::*;
use crate::inventory::console::*;
use crate::inventory::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The `(argument, label prefix)` text filters of `search_retention_gc`.
const RETENTION_ARGS: [(&str, &str); 7] = [
    ("stage", "retention-gc"),
    ("object-ref", "retention-gc-object"),
    ("subsystem", "retention-gc-subsystem"),
    ("decision", "retention-gc-decision"),
    ("plan-ref", "retention-gc-plan"),
    ("apply-ref", "retention-gc-apply"),
    ("execution-ref", "retention-gc-execution"),
];

/// The `(argument, label prefix)` text filters of `search_replay_evidence`.
const REPLAY_ARGS: [(&str, &str); 18] = [
    ("stage", "deterministic-replay"),
    ("decision", "replay-decision"),
    ("divergence", "replay-divergence"),
    ("actor-id", "replay-actor"),
    ("handler-profile-ref", "replay-handler-profile"),
    ("expected-report-ref", "replay-expected-report"),
    ("actual-report-ref", "replay-actual-report"),
    ("final-state-ref", "replay-final-state"),
    ("expected-ref", "replay-expected-ref"),
    ("actual-ref", "replay-actual-ref"),
    ("expected-output-ref", "replay-expected-output"),
    ("actual-output-ref", "replay-actual-output"),
    ("expected-effect-log-ref", "replay-expected-effect-log"),
    ("actual-effect-log-ref", "replay-actual-effect-log"),
    ("expected-final-state-ref", "replay-expected-final-state"),
    ("actual-final-state-ref", "replay-actual-final-state"),
    ("release-replay-verify-ref", "release-dogfood-replay-verify"),
    ("release-replay-index-ref", "release-dogfood-replay-index"),
];

/// The catalog operation a tool runs; the shell runs it against its stores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Route {
    List(ListInput),
    View(ViewInput),
    Search(SearchInput),
    Dependencies(GraphInput),
    Dependents(GraphInput),
    Impact(GraphInput),
    Receipts(GraphInput),
    ShortId(ShortIdInput),
    ChunkStore(ChunkStoreInput),
}

/// The operation `request.tool` runs. `release_snapshot_kind` is the artifact kind of release
/// snapshots, which `show_release_snapshot` searches by.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn route(request: &Request, release_snapshot_kind: &str) -> Result<Route> {
    match request.tool.as_str() {
        "catalog.list" | "list_artifacts" => Ok(list_route(request)),
        "catalog.view" | "view_artifact" | "view_transcript" => view_route(request),
        "catalog.chunk_store" | "search_chunk_store" => Ok(Route::ChunkStore(ChunkStoreInput {
            visibility: request.visibility.clone(),
        })),
        "catalog.deps" | "list_dependencies" => graph_input(request).map(Route::Dependencies),
        "catalog.dependents" | "list_dependents" => graph_input(request).map(Route::Dependents),
        "impact_query" => graph_input(request).map(Route::Impact),
        "view_receipts" | "show_receipt" | "search_receipts" => graph_input(request).map(Route::Receipts),
        "catalog.short_id" | "short_id_resolve" => short_id_route(request),
        "show_release_snapshot" if optional_arg_string(&request.args, "reference").is_some() => view_route(request),
        tool => search_route(request, tool, molten_preserves_core::view::FieldLabel(release_snapshot_kind)),
    }
}

fn list_route(request: &Request) -> Route {
    Route::List(ListInput {
        kind: optional_arg_string(&request.args, "kind"),
        visibility: request.visibility.clone(),
    })
}

fn view_route(request: &Request) -> Result<Route> {
    let reference = required_arg_string(&request.args, "reference")?;
    Ok(Route::View(ViewInput {
        reference,
        include_payload: arg_bool(&request.args, "payload", false)?,
        redacted: arg_bool(&request.args, "redacted", true)?,
        visibility: request.visibility.clone(),
    }))
}

fn graph_input(request: &Request) -> Result<GraphInput> {
    Ok(GraphInput {
        reference: required_arg_string(&request.args, "reference")?,
        transitive: arg_bool(&request.args, "transitive", false)?,
        visibility: request.visibility.clone(),
    })
}

fn short_id_route(request: &Request) -> Result<Route> {
    let prefix = required_arg_string(&request.args, "prefix")?;
    let min_chars = match arg_u64(&request.args, "min-length")? {
        Some(value) => usize::try_from(value)
            .map_err(|error| KernelError::invalid_harness(format!("catalog MCP min-length is unsupported: {error}")))?,
        None => DEFAULT_SHORT_ID_MIN_LENGTH,
    };
    Ok(Route::ShortId(ShortIdInput {
        prefix,
        min_chars,
        visibility: request.visibility.clone(),
    }))
}

fn search_route(
    request: &Request,
    tool: &str,
    release_snapshot_kind: molten_preserves_core::view::FieldLabel<'_>,
) -> Result<Route> {
    let args = &request.args;
    let filters = match tool {
        "search_by_schema" => required_filter(args, "schema-ref", Filter::SchemaRef)?,
        "search_by_effect" => required_filter(args, "effect-ref", Filter::EffectRef)?,
        "list_upgrade_sessions" => defaulted_filters(args, Filter::UpgradeStatus("planned".to_string()))?,
        "search_transcripts" => defaulted_filters(args, Filter::TranscriptStatus("pass".to_string()))?,
        "show_release_snapshot" => release_snapshot_filters(args, release_snapshot_kind.as_str())?,
        "list_provenance" | "search_provenance" => provenance_filters(args)?,
        "search_retention_gc" => labelled_filters(args, "retention-gc:", &RETENTION_ARGS)?,
        "search_replay_evidence" => labelled_filters(args, "deterministic-replay:", &REPLAY_ARGS)?,
        "catalog.search" | "search_artifacts" | "explain_evidence" => filters_from_args(args)?,
        _ => {
            return Err(KernelError::invalid_harness(format!(
                "catalog MCP tool {tool} is not in the read-only dispatch allow-list"
            )));
        }
    };
    debug_assert!(!tool.is_empty());
    debug_assert!(filters.len() <= MAX_FILTERS);
    Ok(Route::Search(SearchInput {
        root_refs: arg_strings(args, "root")?,
        include_dependencies: arg_bool(args, "include-dependencies", true)?,
        include_dependents: arg_bool(args, "include-dependents", true)?,
        filters,
        visibility: request.visibility.clone(),
    }))
}

fn required_filter(args: &[PackedValue], label: &str, convert: fn(String) -> Filter) -> Result<Vec<Filter>> {
    let value = required_arg_string(args, label)?;
    let mut filters = filters_from_args(args)?;
    push_filter(&mut filters, convert(value))?;
    Ok(filters)
}

fn defaulted_filters(args: &[PackedValue], default: Filter) -> Result<Vec<Filter>> {
    let mut filters = filters_from_args(args)?;
    if filters.is_empty() {
        push_filter(&mut filters, default)?;
    }
    Ok(filters)
}

fn release_snapshot_filters(args: &[PackedValue], release_snapshot_kind: &str) -> Result<Vec<Filter>> {
    let mut filters = filters_from_args(args)?;
    push_filter(&mut filters, Filter::ArtifactKind(release_snapshot_kind.to_string()))?;
    push_optional_text_filter(
        &mut filters,
        args,
        molten_preserves_core::view::FieldLabel("namespace"),
        "release-snapshot-namespace",
    )?;
    push_optional_text_filter(
        &mut filters,
        args,
        molten_preserves_core::view::FieldLabel("snapshot-id"),
        "release-snapshot-id",
    )?;
    push_optional_text_filter(
        &mut filters,
        args,
        molten_preserves_core::view::FieldLabel("caveat"),
        "release-snapshot-caveat",
    )?;
    debug_assert!(!filters.is_empty());
    debug_assert!(filters.len() <= MAX_FILTERS);
    Ok(filters)
}

fn provenance_filters(args: &[PackedValue]) -> Result<Vec<Filter>> {
    let mut filters = filters_from_args(args)?;
    push_filter(&mut filters, Filter::Text("provenance:".to_string()))?;
    push_optional_text_filter(
        &mut filters,
        args,
        molten_preserves_core::view::FieldLabel("trust-state"),
        "provenance-trust-state",
    )?;
    push_optional_text_filter(
        &mut filters,
        args,
        molten_preserves_core::view::FieldLabel("decision"),
        "provenance-decision",
    )?;
    Ok(filters)
}

fn labelled_filters(args: &[PackedValue], marker: &str, labels: &[(&str, &str)]) -> Result<Vec<Filter>> {
    let mut filters = filters_from_args(args)?;
    push_filter(&mut filters, Filter::Text(marker.to_string()))?;
    for (arg_name, prefix) in labels {
        push_optional_text_filter(&mut filters, args, molten_preserves_core::view::FieldLabel(arg_name), prefix)?;
    }
    Ok(filters)
}
