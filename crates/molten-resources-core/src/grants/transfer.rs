//! Resource kinds metered on data movement: blobs, storage, network, remote fetches, and traces.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub const KIND_BLOB_BYTES: &str = "blob-bytes";
pub const KIND_STORAGE_BYTES: &str = "storage-bytes";
pub const KIND_NETWORK_MESSAGES: &str = "network-messages";
pub const KIND_NETWORK_BYTES: &str = "network-bytes";
pub const KIND_REMOTE_FETCHES: &str = "remote-fetches";
pub const KIND_TRACE_BYTES: &str = "trace-bytes";
