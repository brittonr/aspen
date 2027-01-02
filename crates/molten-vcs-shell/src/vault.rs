//! Persistent BLAKE3 Content-Addressed Store (`blobs/<2-hex>/<64-hex>`) + Redb durable index
//! (`vcs.redb`) backing [`molten_vcs_core::RepositoryStateMachine`].
//!
//! Security invariants:
//! - Every blob write verifies BLAKE3 integrity and publishes atomically via temp file + `sync_all`
//!   + `rename`.
//! - Every blob read checks `symlink_metadata` (refusing symlinks) and recomputes BLAKE3, failing
//!   closed on any on-disk corruption.
//! - Every tree/commit read re-verifies its canonical Merkle digest.
//! - Every state mutation commits the canonical Preserves snapshot and secondary indices inside a
//!   single Redb write transaction.

mod cas;
mod fault;
pub(crate) mod fs;
mod index;
mod objects;
mod schema;

pub use cas::AspenRepositoryStore;
pub use cas::MAX_BLOB_BYTES;
pub use cas::MAX_TRAVERSAL_DEPTH;
pub use fault::RepositoryStoreError;
pub use fault::RepositoryStoreStatus;
pub use fs::ensure_dir_no_symlink;
pub use fs::read_regular_file_bounded;
pub use fs::reject_if_symlink;
pub use fs::resolve_safe_child_path;
pub use fs::write_verified_file;
pub use objects::GitOidKey;
