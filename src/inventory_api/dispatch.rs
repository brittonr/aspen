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
    execute_route(catalog, chunk_root, route)
}

fn execute_route(
    catalog: crate::inventory::walk::Stores<'_>,
    chunk_root: Option<&Path>,
    route: Route,
) -> Result<Answer> {
    match route {
        Route::List(input) => Ok(catalog.list(&input)?.into()),
        Route::View(input) => Ok(catalog.view(&input)?.into()),
        Route::Search(input) => Ok(catalog.search(&input)?.into()),
        Route::Dependencies(input) => Ok(catalog.dependencies(&input)?.into()),
        Route::Dependents(input) => Ok(catalog.dependents(&input)?.into()),
        Route::Impact(input) => Ok(catalog.impact(&input)?.into()),
        Route::Receipts(input) => Ok(catalog.receipts(&input)?.into()),
        Route::ShortId(input) => Ok(catalog.resolve_short_id(&input)?.into()),
        Route::ChunkStore(input) => {
            let Some(chunk_root) = chunk_root else {
                return Err(crate::failures::Failure::invalid_harness(
                    "catalog MCP chunk-store tool requires a chunk store root supplied by the caller",
                ));
            };
            Ok(crate::inventory::walk::chunks::chunk_store(chunk_root, &input)?.into())
        }
    }
}
