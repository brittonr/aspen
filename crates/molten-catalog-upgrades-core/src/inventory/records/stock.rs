//! `chunk-store-catalog-v1` and `chunk-manifest-catalog-v1` values.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::failure::*;
use crate::inventory::fields::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Store-wide chunk counts over the visible manifests.
#[derive(Debug, Clone, Copy)]
pub struct ChunkStoreStatusInput<'a> {
    pub manifest_refs: &'a [String],
    pub total_chunk_refs: usize,
    pub unique_chunks: usize,
    pub available_chunks: usize,
    pub missing_chunks: usize,
    pub manifest_pins: usize,
    pub chunk_pins: usize,
    pub dedup_hits: usize,
}

/// One visible manifest and its chunk availability, pins, and hidden-chunk count.
#[derive(Debug, Clone, Copy)]
pub struct ChunkManifestInput<'a> {
    pub manifest_ref: &'a str,
    pub object_kind: &'a str,
    pub root_ref: &'a str,
    pub total_len: u64,
    pub chunk_size_bytes: u64,
    pub chunk_count: usize,
    pub is_manifest_pinned: bool,
    pub available_chunks: usize,
    pub missing_chunks: usize,
    pub chunk_pins: usize,
    pub hidden_chunk_count: usize,
    pub visible_chunks: &'a [String],
}

fn count(value: usize, label: &str) -> Result<PackedValue> {
    Ok(u64_value(usize_to_u64(value, label)?))
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn chunk_store_status_value(input: &ChunkStoreStatusInput<'_>) -> Result<PackedValue> {
    validate_refs(input.manifest_refs, "chunk catalog manifest ref")?;
    let ratio_bps = dedup_ratio_bps(DedupCounts {
        total_chunk_refs: input.total_chunk_refs,
        dedup_hits: input.dedup_hits,
    })?;
    debug_assert!(input.manifest_refs.iter().all(|reference| !reference.is_empty()));
    debug_assert!(input.total_chunk_refs > 0 || ratio_bps == 0);
    Ok(record("chunk-store-catalog-v1", vec![
        string("molten.catalog.chunk-store.v1"),
        record("manifests", vec![
            count(input.manifest_refs.len(), "chunk catalog manifests")?,
            refs_sequence(input.manifest_refs),
        ]),
        record("chunks", vec![
            count(input.total_chunk_refs, "chunk catalog total chunks")?,
            count(input.unique_chunks, "chunk catalog unique chunks")?,
            count(input.available_chunks, "chunk catalog available chunks")?,
            count(input.missing_chunks, "chunk catalog missing chunks")?,
        ]),
        record("pins", vec![
            count(input.manifest_pins, "chunk catalog manifest pins")?,
            count(input.chunk_pins, "chunk catalog chunk pins")?,
        ]),
        record("dedup", vec![
            count(input.dedup_hits, "chunk catalog dedup hits")?,
            u64_value(ratio_bps),
        ]),
        record("classifications", vec![sequence(vec![
            string("chunk-store:status"),
            string("chunk-store:availability"),
            string("chunk-store:dedup"),
            string("chunk-store:pins"),
        ])]),
        checks_value(&passing(&["chunk-availability-visible", "pin-state-visible", "dedup-ratio-derived"])),
    ]))
}

pub fn chunk_manifest_value(input: &ChunkManifestInput<'_>) -> Result<PackedValue> {
    validate_ref(input.manifest_ref, molten_preserves_core::view::FieldLabel("chunk catalog manifest ref"))?;
    validate_ref(input.root_ref, molten_preserves_core::view::FieldLabel("chunk catalog root ref"))?;
    validate_refs(input.visible_chunks, "chunk catalog chunk ref")?;
    let availability = availability(input);
    debug_assert!(!input.manifest_ref.is_empty());
    debug_assert!(!availability.is_empty());
    Ok(record("chunk-manifest-catalog-v1", vec![
        string("molten.catalog.chunk-manifest.v1"),
        record("manifest", vec![
            string(input.manifest_ref),
            string(input.object_kind),
            string(input.root_ref),
        ]),
        record("size", vec![
            u64_value(input.total_len),
            u64_value(input.chunk_size_bytes),
            count(input.chunk_count, "chunk catalog manifest chunks")?,
        ]),
        record("availability", vec![
            string(availability),
            count(input.available_chunks, "chunk catalog available chunks")?,
            count(input.missing_chunks, "chunk catalog missing chunks")?,
            refs_sequence(input.visible_chunks),
        ]),
        record("pins", vec![
            bool_value(BooleanAtom::from(input.is_manifest_pinned)),
            count(input.chunk_pins, "chunk catalog chunk pins")?,
        ]),
        record("redaction", vec![count(input.hidden_chunk_count, "chunk catalog hidden chunks")?]),
        manifest_classifications(input, availability),
        checks_value(&passing(&["manifest-identity", "chunk-availability-visible", "pin-state-visible"])),
    ]))
}

fn availability(input: &ChunkManifestInput<'_>) -> &'static str {
    if input.missing_chunks == 0 {
        "complete"
    } else if input.available_chunks == 0 {
        "missing"
    } else {
        "partial"
    }
}

fn manifest_classifications(input: &ChunkManifestInput<'_>, availability: &str) -> PackedValue {
    let pin = if input.is_manifest_pinned {
        "chunk-store-pin:pinned"
    } else {
        "chunk-store-pin:unpinned"
    };
    record("classifications", vec![sequence(vec![
        string("chunk-store:manifest"),
        string(format!("chunk-store-object-kind:{}", input.object_kind)),
        string(format!("chunk-store-availability:{availability}")),
        string(pin),
    ])])
}

pub(crate) struct DedupCounts {
    pub(crate) total_chunk_refs: usize,
    pub(crate) dedup_hits: usize,
}

/// Deduplicated chunk references per 10 000 chunk references.
pub(crate) fn dedup_ratio_bps(counts: DedupCounts) -> Result<u64> {
    if counts.total_chunk_refs == 0 {
        return Ok(0);
    }
    let numerator = counts
        .dedup_hits
        .checked_mul(10_000)
        .ok_or_else(|| KernelError::invalid_harness("chunk catalog dedup ratio overflow"))?;
    let ratio = numerator
        .checked_div(counts.total_chunk_refs)
        .ok_or_else(|| KernelError::invalid_harness("chunk catalog dedup ratio divisor is zero"))?;
    usize_to_u64(ratio, "chunk catalog dedup ratio")
}
