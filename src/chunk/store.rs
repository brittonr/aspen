//! Content-addressed chunk store (`molten::blocks`): chunking, manifests, pins, GC,
//! lineage, and Iroh/peer exchange.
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

#[path = "store/mod.rs"]
mod tree;

use self::tree::exchange;
use self::tree::history;
use self::tree::integrity;
use self::tree::layout;
use self::tree::limits;
use self::tree::local;
use self::tree::planner;
use self::tree::registry;
use self::tree::retire;
use self::tree::wire;
pub use self::tree::*;
