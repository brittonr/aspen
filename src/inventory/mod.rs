//! Local artifact catalog (`molten::inventory`): list, search, view, dependency, impact, receipt,
//! short-id and chunk-store queries over the artifact registry, the ledger, and the chunk store.
//!
//! The catalog values, filter matching, short-id resolution, receipt parsing, operator summaries
//! and the classification labels of kernel-reachable artifacts live in
//! `molten_catalog_upgrades_core::inventory`. This shell walks the registry, ledger and chunk store
//! (`walk`), reads and redacts payloads, renders public text for text filters, owns the
//! classification table and its probes over root-only records, and bridges `IOValue`.

/// Registry, ledger and chunk-store walks over kernel (`PackedValue`) results; the agent console
/// shell runs its routes through them.
pub(crate) mod walk;

#[cfg(test)]
pub(crate) mod tests;

mod core_exports {
    pub use molten_catalog_upgrades_core::inventory::ChunkStoreInput;
    pub use molten_catalog_upgrades_core::inventory::DEFAULT_SHORT_ID_MIN_LENGTH;
    pub use molten_catalog_upgrades_core::inventory::Filter;
    pub use molten_catalog_upgrades_core::inventory::GraphInput;
    pub use molten_catalog_upgrades_core::inventory::ListInput;
    pub use molten_catalog_upgrades_core::inventory::SearchInput;
    pub use molten_catalog_upgrades_core::inventory::ShortIdInput;
    pub use molten_catalog_upgrades_core::inventory::TOOL_VERSION;
    pub use molten_catalog_upgrades_core::inventory::ViewInput;
    pub use molten_catalog_upgrades_core::inventory::VisibilityInput;
}

pub use self::core_exports::*;

type IoValue = preserves::IOValue;
type Path = std::path::Path;
type Result<T, E = crate::failures::Failure> = core::result::Result<T, E>;

pub type Summary = molten_catalog_upgrades_core::inventory::Summary<IoValue>;
pub type QueryResult = molten_catalog_upgrades_core::inventory::QueryResult<IoValue>;
pub type ShortIdResolution = molten_catalog_upgrades_core::inventory::ShortIdResolution<IoValue>;
pub type Receipt = molten_catalog_upgrades_core::inventory::Receipt<IoValue>;

fn stores<'a>(registry_root: &'a Path, ledger_root: Option<&'a Path>) -> walk::Stores<'a> {
    walk::Stores {
        registry_root,
        ledger_root,
    }
}

mod queries {
    use super::*;

    pub fn list(registry_root: &Path, ledger_root: Option<&Path>, input: &ListInput) -> Result<QueryResult> {
        stores(registry_root, ledger_root).list(input)?.try_map_values(walk::io)
    }

    pub fn search(registry_root: &Path, ledger_root: Option<&Path>, input: &SearchInput) -> Result<QueryResult> {
        stores(registry_root, ledger_root).search(input)?.try_map_values(walk::io)
    }

    pub fn view(registry_root: &Path, ledger_root: Option<&Path>, input: &ViewInput) -> Result<QueryResult> {
        stores(registry_root, ledger_root).view(input)?.try_map_values(walk::io)
    }

    pub fn dependencies(registry_root: &Path, ledger_root: Option<&Path>, input: &GraphInput) -> Result<QueryResult> {
        stores(registry_root, ledger_root).dependencies(input)?.try_map_values(walk::io)
    }

    pub fn dependents(registry_root: &Path, ledger_root: Option<&Path>, input: &GraphInput) -> Result<QueryResult> {
        stores(registry_root, ledger_root).dependents(input)?.try_map_values(walk::io)
    }

    // r[impl molten.catalog.share_like_linked_views]
    // r[impl molten.catalog.redaction_authorization]
    pub fn impact(registry_root: &Path, ledger_root: Option<&Path>, input: &GraphInput) -> Result<QueryResult> {
        stores(registry_root, ledger_root).impact(input)?.try_map_values(walk::io)
    }

    pub fn receipts(registry_root: &Path, ledger_root: Option<&Path>, input: &GraphInput) -> Result<QueryResult> {
        stores(registry_root, ledger_root).receipts(input)?.try_map_values(walk::io)
    }

    pub fn chunk_store(chunk_root: &Path, input: &ChunkStoreInput) -> Result<QueryResult> {
        walk::chunks::chunk_store(chunk_root, input)?.try_map_values(walk::io)
    }

    pub fn resolve_short_id(
        registry_root: &Path,
        ledger_root: Option<&Path>,
        input: &ShortIdInput,
    ) -> Result<ShortIdResolution> {
        stores(registry_root, ledger_root).resolve_short_id(input)?.try_map_values(walk::io)
    }

    pub fn parse_receipt(value: &IoValue) -> Result<Receipt> {
        let receipt = molten_catalog_upgrades_core::inventory::parse_receipt(&walk::packed(value)?)?;
        Ok(receipt.with_value(value.clone()))
    }

    pub fn summary(value: &IoValue) -> Result<String> {
        Ok(molten_catalog_upgrades_core::inventory::summary(&walk::packed(value)?)?)
    }
}

pub use self::queries::*;
