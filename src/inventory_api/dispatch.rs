//! Runs a routed agent request against the registry, ledger and chunk store.

use molten_catalog_upgrades_core::inventory::console::*;

type Path = super::Path;
type Result<T, E = crate::failures::Failure> = super::Result<T, E>;

/// The catalog answer to `request`; routing, store, and missing chunk-root denials are errors the
/// caller turns into a fail-closed call.
pub(super) fn run(
    registry_root: &Path,
    ledger_root: Option<&Path>,
    chunk_root: Option<&Path>,
    request: &Request,
) -> Result<Answer> {
    let route = molten_catalog_upgrades_core::inventory::console::route(
        request,
        crate::objects::RELEASE_SNAPSHOT_ARTIFACT_KIND,
    )?;
    let catalog = crate::inventory::walk::Stores {
        registry_root,
        ledger_root,
    };
    let result = match route {
        Route::List(input) => catalog.list(&input),
        Route::View(input) => catalog.view(&input),
        Route::Search(input) => catalog.search(&input),
        Route::Dependencies(input) => catalog.dependencies(&input),
        Route::Dependents(input) => catalog.dependents(&input),
        Route::Impact(input) => catalog.impact(&input),
        Route::Receipts(input) => catalog.receipts(&input),
        Route::ShortId(input) => return Ok(catalog.resolve_short_id(&input)?.into()),
        Route::ChunkStore(input) => {
            let Some(chunk_root) = chunk_root else {
                return Err(crate::failures::Failure::invalid_harness(
                    "catalog MCP chunk-store tool requires a chunk store root supplied by the caller",
                ));
            };
            crate::inventory::walk::chunks::chunk_store(chunk_root, &input)
        }
    };
    Ok(result?.into())
}
