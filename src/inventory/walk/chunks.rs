//! The chunk-store catalog: a scan of the visible manifests, their chunk availability, pins,
//! and deduplication.

use super::reach::*;
use super::*;

type ChunkRef = crate::blocks::ChunkRef;
type Set<T> = std::collections::BTreeSet<T>;

pub(crate) fn chunk_store(chunk_root: &Path, input: &ChunkStoreInput) -> Result<QueryResult> {
    molten_catalog_upgrades_core::inventory::validate_visibility(&input.visibility)?;
    let hidden = molten_catalog_upgrades_core::inventory::hidden_set(&input.visibility);
    let scan = StoreScan::new(chunk_root, hidden)?.scan()?;
    let mut items = Vec::new();
    crate::bounded::push(&mut items, scan.status_value()?, MAX_CATALOG_ITEMS, "chunk catalog items")?;
    let query =
        molten_catalog_upgrades_core::inventory::chunk_store_query(&scan.visible_manifest_refs, &input.visibility)?;
    for item in scan.manifest_items {
        crate::bounded::push(&mut items, item, MAX_CATALOG_ITEMS, "chunk catalog items")?;
    }
    super::finish("chunk-store", &query, items, Vec::new())
}

struct StoreScan<'a> {
    chunk_root: &'a Path,
    hidden: Set<String>,
    available_chunk_refs: Set<String>,
    visible_manifest_refs: Vec<String>,
    manifest_items: Vec<Packed>,
    total_chunk_refs: usize,
    visible_unique_chunks: Set<String>,
    visible_available_chunks: Set<String>,
    visible_missing_chunks: Set<String>,
    visible_manifest_pins: usize,
    visible_chunk_pins: Set<String>,
}

#[derive(Default)]
struct ManifestScan {
    visible_chunks: Vec<String>,
    hidden_chunk_count: usize,
    available: usize,
    missing: usize,
    chunk_pins: usize,
}

fn increment(count: usize, label: &str) -> Result<usize> {
    crate::bounded::checked_count_sum(
        crate::bounded::CountSumBound {
            left: count,
            right: 1,
            maximum: MAX_CATALOG_REFS,
        },
        label,
    )
}

impl<'a> StoreScan<'a> {
    fn new(chunk_root: &'a Path, hidden: Set<String>) -> Result<Self> {
        Ok(Self {
            chunk_root,
            hidden,
            available_chunk_refs: crate::blocks::list_chunk_refs(chunk_root)?.into_iter().collect(),
            visible_manifest_refs: Vec::new(),
            manifest_items: Vec::new(),
            total_chunk_refs: 0,
            visible_unique_chunks: Set::new(),
            visible_available_chunks: Set::new(),
            visible_missing_chunks: Set::new(),
            visible_manifest_pins: 0,
            visible_chunk_pins: Set::new(),
        })
    }

    fn scan(mut self) -> Result<Self> {
        for manifest_ref in crate::blocks::list_manifest_refs(self.chunk_root)? {
            self.add_manifest(manifest_ref)?;
        }
        Ok(self)
    }

    fn status_value(&self) -> Result<Packed> {
        Ok(molten_catalog_upgrades_core::inventory::chunk_store_status_value(&ChunkStoreStatusInput {
            manifest_refs: &self.visible_manifest_refs,
            total_chunk_refs: self.total_chunk_refs,
            unique_chunks: self.visible_unique_chunks.len(),
            available_chunks: self.visible_available_chunks.len(),
            missing_chunks: self.visible_missing_chunks.len(),
            manifest_pins: self.visible_manifest_pins,
            chunk_pins: self.visible_chunk_pins.len(),
            dedup_hits: self.total_chunk_refs.saturating_sub(self.visible_unique_chunks.len()),
        })?)
    }

    fn add_manifest(&mut self, manifest_ref: String) -> Result<()> {
        if self.hidden.contains(&manifest_ref) {
            return Ok(());
        }
        let manifest = crate::blocks::read_manifest(self.chunk_root, &manifest_ref)?;
        if self.hidden.contains(&manifest.root_ref) {
            return Ok(());
        }
        let label = "chunk catalog manifest refs";
        crate::bounded::push(&mut self.visible_manifest_refs, manifest_ref.clone(), MAX_CATALOG_REFS, label)?;
        let is_manifest_pinned = crate::blocks::manifest_is_pinned(self.chunk_root, &manifest_ref)?;
        if is_manifest_pinned {
            self.visible_manifest_pins = increment(self.visible_manifest_pins, "chunk catalog pins")?;
        }
        let stats = self.add_chunks(&manifest.chunks)?;
        debug_assert_eq!(stats.available.saturating_add(stats.missing), stats.visible_chunks.len());
        debug_assert!(!manifest.manifest_ref.is_empty());
        let item = molten_catalog_upgrades_core::inventory::chunk_manifest_value(&ChunkManifestInput {
            manifest_ref: &manifest.manifest_ref,
            object_kind: &manifest.object_kind,
            root_ref: &manifest.root_ref,
            total_len: manifest.total_len,
            chunk_size_bytes: manifest.chunk_size_bytes,
            chunk_count: manifest.chunks.len(),
            is_manifest_pinned,
            available_chunks: stats.available,
            missing_chunks: stats.missing,
            chunk_pins: stats.chunk_pins,
            hidden_chunk_count: stats.hidden_chunk_count,
            visible_chunks: &stats.visible_chunks,
        })?;
        crate::bounded::push(&mut self.manifest_items, item, MAX_CATALOG_ITEMS, "chunk catalog items")
    }

    fn add_chunks(&mut self, chunks: &[ChunkRef]) -> Result<ManifestScan> {
        let mut stats = ManifestScan::default();
        for chunk in chunks {
            self.total_chunk_refs = increment(self.total_chunk_refs, "chunk catalog chunk refs")?;
            if self.hidden.contains(&chunk.chunk_ref) {
                stats.hidden_chunk_count = increment(stats.hidden_chunk_count, "chunk catalog hidden chunks")?;
                continue;
            }
            let unique = &mut self.visible_unique_chunks;
            insert_bounded(unique, chunk.chunk_ref.clone(), MAX_CATALOG_REFS, "chunk catalog unique chunks")?;
            let label = "chunk catalog visible chunks";
            crate::bounded::push(&mut stats.visible_chunks, chunk.chunk_ref.clone(), MAX_CATALOG_REFS, label)?;
            self.add_available(chunk, &mut stats)?;
            self.add_pin(chunk, &mut stats)?;
        }
        Ok(stats)
    }

    fn add_available(&mut self, chunk: &ChunkRef, stats: &mut ManifestScan) -> Result<()> {
        debug_assert!(!chunk.chunk_ref.is_empty());
        let before = stats.available.saturating_add(stats.missing);
        let chunk_ref = chunk.chunk_ref.clone();
        if self.available_chunk_refs.contains(&chunk.chunk_ref) {
            stats.available = increment(stats.available, "chunk catalog available")?;
            insert_bounded(
                &mut self.visible_available_chunks,
                chunk_ref,
                MAX_CATALOG_REFS,
                "chunk catalog available chunks",
            )?;
        } else {
            stats.missing = increment(stats.missing, "chunk catalog missing")?;
            insert_bounded(
                &mut self.visible_missing_chunks,
                chunk_ref,
                MAX_CATALOG_REFS,
                "chunk catalog missing chunks",
            )?;
        }
        debug_assert_eq!(stats.available.saturating_add(stats.missing), before.saturating_add(1));
        Ok(())
    }

    fn add_pin(&mut self, chunk: &ChunkRef, stats: &mut ManifestScan) -> Result<()> {
        if crate::blocks::chunk_is_pinned(self.chunk_root, &chunk.chunk_ref)? {
            stats.chunk_pins = increment(stats.chunk_pins, "chunk catalog chunk pins")?;
            let pins = &mut self.visible_chunk_pins;
            insert_bounded(pins, chunk.chunk_ref.clone(), MAX_CATALOG_REFS, "chunk catalog pinned chunks")?;
        }
        Ok(())
    }
}
