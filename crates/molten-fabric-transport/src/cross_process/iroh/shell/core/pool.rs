//! Persistent multiplexed Iroh peer connection pool (`molten/mesh-pool/2`).
//!
//! Caches live authenticated QUIC connections per peer with bounded peer count, idle timeout, and
//! per-connection stream rotation limits so repeated frames reuse an established QUIC session
//! with zero per-frame handshake overhead. Every frame is acknowledged with a compact 32-byte
//! BLAKE3 digest instead of echoing the full payload.

#[path = "pool/server.rs"]
mod accept;
#[path = "pool/client.rs"]
mod dialer;
#[path = "pool/config.rs"]
mod options;
#[cfg(test)]
#[path = "pool/tests.rs"]
mod tests;

pub use self::accept::MeshPoolServer;
pub use self::dialer::MeshPoolClient;
pub use self::options::DEFAULT_POOL_IDLE_TIMEOUT;
pub use self::options::DEFAULT_POOL_MAX_CONCURRENT_BIDI;
pub use self::options::DEFAULT_POOL_MAX_FRAME_BYTES;
pub use self::options::DEFAULT_POOL_MAX_PEERS;
pub use self::options::DEFAULT_POOL_MAX_STREAMS_PER_CONN;
pub use self::options::MESH_POOL_ALPN;
pub use self::options::MeshPeerTarget;
pub use self::options::MeshPoolConfig;
pub use self::options::MeshPoolStats;
