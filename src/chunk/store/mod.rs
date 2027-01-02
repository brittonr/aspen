//! Content-addressed chunk store: fixed-size chunking, manifests, receipts, Redb index, pins, GC,
//! lineage, and Iroh/peer exchange.
//!
//! The public surface is re-exported here by name and reached through both the hidden
//! `molten::blocks` path and the `chunk_store` facade alias. `src/lib.rs` mounts this file with
//! `#[path]`, so each submodule names its file under `store/` explicitly. Submodules own one
//! responsibility each and reference siblings by qualified `crate::blocks::` paths.
//!
//! Former shard items stay public at their old `molten::blocks::` paths:
//!
//! ```
//! let put: fn(&std::path::Path, &str, &[u8], u64) -> molten::failures::Result<molten::blocks::ChunkPut> =
//!     molten::blocks::put_bytes;
//! let parse: fn(&preserves::IOValue, Option<&str>) -> molten::failures::Result<molten::blocks::ChunkManifest> =
//!     molten::blocks::parse_manifest_value;
//! let _ = (put, parse, molten::blocks::evaluate_chunk_availability);
//! assert_eq!(molten::blocks::FIXED_V1_CHUNKER, molten::blocks::FIXED_V1_CHUNKER);
//! assert_eq!(molten::blocks::DEFAULT_FIXED_V1_CHUNK_SIZE, 64 * 1024);
//! let _: Option<molten::blocks::ChunkTraversalSyncPlan> = None;
//! let _: Option<molten::blocks::RemoteRangeReadbackReceipt> = None;
//! ```

#[path = "blob_store/mod.rs"]
pub(super) mod depot;
pub(super) mod exchange;
pub(super) mod guard;
pub(super) mod history;
pub(super) mod layout;
pub(super) mod limits;
pub(super) mod local;
pub(super) mod model;
pub(super) mod planner;
pub(super) mod registry;
pub(super) mod retire;
#[cfg(test)]
mod tests;
pub(super) mod wire;

mod facade {
    mod depot_exchange {
        pub use super::super::depot::BlobPutOutcome;
        pub use super::super::depot::DEFAULT_MAX_BLOB_BYTES;
        pub use super::super::depot::PersistentBlobStore;
        pub use super::super::depot::iroh_hash_from_ref;
        pub use super::super::depot::ref_from_iroh_hash;
        pub use super::super::depot::validate_blob_ref;
        pub use super::super::exchange::announce::publish_iroh_blobs;
        pub use super::super::exchange::announce::publish_iroh_blobs_with_roots;
        pub use super::super::exchange::landing::fetch_iroh_blobs;
        pub use super::super::exchange::landing::fetch_iroh_blobs_with_roots;
        pub use super::super::exchange::mirror::sync_missing_chunks;
        pub use super::super::exchange::mirror::sync_missing_chunks_with_roots;
    }

    mod history_census {
        pub use super::super::history::assemble::build_chunk_lineage;
        pub use super::super::history::assemble::build_chunk_lineage_with_root;
        pub use super::super::history::audit::parse_chunk_lineage_value;
        pub use super::super::local::census::evaluate_chunk_availability;
        pub use super::super::local::census::list_chunk_refs;
        pub use super::super::local::census::list_chunk_refs_with_root;
        pub use super::super::local::census::list_manifest_refs;
        pub use super::super::local::census::list_manifest_refs_with_root;
        pub use super::super::local::census::list_receipt_refs;
        pub use super::super::local::census::list_receipt_refs_with_root;
        pub use super::super::local::census::read_receipt;
        pub use super::super::local::census::read_receipt_with_root;
    }

    mod hold_ops {
        pub use super::super::local::hold::chunk_is_pinned;
        pub use super::super::local::hold::chunk_is_pinned_with_root;
        pub use super::super::local::hold::manifest_is_pinned;
        pub use super::super::local::hold::manifest_is_pinned_with_root;
        pub use super::super::local::hold::pin_chunk;
        pub use super::super::local::hold::pin_chunk_with_root;
        pub use super::super::local::hold::pin_manifest;
        pub use super::super::local::hold::pin_manifest_with_root;
        pub use super::super::local::hold::unpin_chunk;
        pub use super::super::local::hold::unpin_chunk_with_root;
        pub use super::super::local::hold::unpin_manifest;
        pub use super::super::local::hold::unpin_manifest_with_root;
    }

    mod local_io {
        pub use super::super::local::ingest::put_bytes;
        pub use super::super::local::ingest::put_bytes_with_metadata;
        pub use super::super::local::ingest::put_bytes_with_root;
        pub use super::super::local::ingest::put_bytes_with_transforms;
        pub use super::super::local::readout::missing_chunks;
        pub use super::super::local::readout::missing_chunks_with_root;
        pub use super::super::local::readout::read_manifest;
        pub use super::super::local::readout::read_manifest_with_root;
        pub use super::super::local::readout::read_object;
        pub use super::super::local::readout::read_object_with_root;
        pub use super::super::local::readout::verify_manifest;
        pub use super::super::local::readout::verify_manifest_with_root;
    }

    mod model_core {
        pub use super::super::local::slice::range_read;
        pub use super::super::local::slice::range_read_with_root;
        pub use super::super::model::CapabilityChunkRoot;
        pub use super::super::model::ChunkAvailabilityDecision;
        pub use super::super::model::ChunkAvailabilityInput;
        pub use super::super::model::ChunkGc;
        pub use super::super::model::ChunkGcInput;
        pub use super::super::model::ChunkIndexRebuild;
        pub use super::super::model::ChunkIndexStatus;
        pub use super::super::model::ChunkIrohFetch;
        pub use super::super::model::ChunkIrohPublish;
        pub use super::super::model::ChunkLineage;
    }

    mod model_records {
        pub use super::super::model::ChunkManifest;
        pub use super::super::model::ChunkPin;
        pub use super::super::model::ChunkPut;
        pub use super::super::model::ChunkRangeRead;
        pub use super::super::model::ChunkRead;
        pub use super::super::model::ChunkReceipt;
        pub use super::super::model::ChunkReceiptCheck;
        pub use super::super::model::ChunkRef;
        pub use super::super::model::ChunkSync;
        pub use super::super::model::ChunkTransforms;
        pub use super::super::model::ChunkVerify;
        pub use super::super::model::DEFAULT_FIXED_V1_CHUNK_SIZE;
    }

    mod model_outboard {
        pub use super::super::model::FIXED_V1_CHUNKER;
        pub use super::super::model::PutBytesWithMetadataInput;
        pub use super::super::model::PutBytesWithTransformsInput;
        pub use super::super::model::open_capability_chunk_root;
        pub use super::super::outboard::RemoteByteSourceHint;
        pub use super::super::outboard::RemoteByteSourceHintInput;
        pub use super::super::outboard::RemoteRangeReadbackInput;
        pub use super::super::outboard::RemoteRangeReadbackReceipt;
        pub use super::super::outboard::remote_byte_source_hint;
        pub use super::super::outboard::verify_remote_range_readback;
    }

    mod planner_ops {
        pub use super::super::planner::ChunkFetchEffect;
        pub use super::super::planner::ChunkSyncResponseInput;
        pub use super::super::planner::ChunkSyncResponseReceipt;
        pub use super::super::planner::ChunkTraversalSyncInput;
        pub use super::super::planner::ChunkTraversalSyncPlan;
        pub use super::super::planner::plan_chunk_traversal_sync;
        pub use super::super::planner::validate_chunk_sync_response;
    }

    mod registry_wire {
        pub use super::super::registry::survey::index_status;
        pub use super::super::registry::survey::index_status_with_root;
        pub use super::super::registry::survey::rebuild_index;
        pub use super::super::registry::survey::rebuild_index_with_root;
        pub use super::super::retire::sweep::gc;
        pub use super::super::retire::sweep::gc_with_root;
        pub use super::super::wire::decode::parse_chunk_ref_value;
        pub use super::super::wire::decode::parse_manifest_value;
        pub use super::super::wire::outcome::parse_receipt_value;
    }

    mod request_types {
        pub use super::super::exchange::announce::IrohPublishRequest;
        pub use super::super::exchange::landing::IrohFetchRequest;
        pub use super::super::local::slice::ChunkByteRange;
    }

    pub use self::depot_exchange::*;
    pub use self::history_census::*;
    pub use self::hold_ops::*;
    pub use self::local_io::*;
    pub use self::model_core::*;
    pub use self::model_outboard::*;
    pub use self::model_records::*;
    pub use self::planner_ops::*;
    pub use self::registry_wire::*;
    pub use self::request_types::*;
}

pub use self::facade::*;
pub(super) use self::guard::*;

/// Reads one chunk file and verifies its domain-separated content ref and recorded length.
pub(crate) fn read_verified_chunk(
    root: &CapabilityChunkRoot,
    chunk: &ChunkRef,
    chunk_size_bytes: usize,
) -> crate::failures::Result<Vec<u8>> {
    let path = layout::chunk_path(&chunk.chunk_ref)?;
    let bytes = root.root().read(&path)?;
    let actual_ref = hash_chunk(&bytes, chunk_size_bytes);
    if actual_ref != chunk.chunk_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "chunk hash mismatch: got {actual_ref}, expected {}",
            chunk.chunk_ref
        )));
    }
    if bytes.len() as u64 != chunk.length_bytes {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "chunk length mismatch: got {}, expected {}",
            bytes.len(),
            chunk.length_bytes
        )));
    }
    Ok(bytes)
}

/// The `fixed_v1` chunk content ref: BLAKE3 over a domain tag, the chunk-size domain, and the chunk
/// bytes.
pub(crate) fn hash_chunk(bytes: &[u8], chunk_size_bytes: usize) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"molten.chunk-store.chunk.fixed_v1\0");
    hasher.update(integrity::chunk_domain(chunk_size_bytes).as_bytes());
    hasher.update(b"\0");
    hasher.update(bytes);
    crate::codec::content_ref_from_blake3_hash(hasher.finalize())
}
