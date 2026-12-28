//! Reusable Aspen Raft runtime built directly on `molten-raft-core` and
//! `molten-coordination-core`, using Iroh QUIC for mutual-authenticated peer
//! transport and Redb for atomic durable hard-state, log, and snapshot storage.
//!
//! Features:
//! - Raft §9.6 Pre-Vote (prevents partitioned or disk-full followers from causing spurious term
//!   churn).
//! - Single-member disk-loss rebuild (`RebuildRequired` / `begin_rebuild`).
//! - Raft §3.10 `TransferLeadership` (`TimeoutNow`) for preferred-leader handoff.
//! - Monotonic `molten-coordination-core` fencing tokens stamped per leader term.
//! - Content-addressed command and snapshot payload replication verified against BLAKE3 hashes
//!   before state-machine application.

#![forbid(unsafe_code)]

pub mod identity;
pub mod node;
pub mod store;
pub mod transport;
pub mod wire;

#[cfg(test)]
mod tests;

pub use identity::MoltenRaftIdentity;
pub use identity::content_ref_bytes;
pub use identity::labeled_ref;
pub use molten_raft_core;
pub use node::AppliedCommand;
pub use node::BootstrapMode;
pub use node::CommitOutcome;
pub use node::RaftNode;
pub use node::RaftNodeConfig;
pub use node::RaftStateMachine;
pub use node::RaftTelemetry;
pub use node::RuntimeError;
pub use node::TermFence;
pub use store::AtomicSnapshotWrite;
pub use store::DEFAULT_REDB_CACHE_BYTES;
pub use store::PersistedHardState;
pub use store::RaftStepBatch;
pub use store::RedbRaftStore;
pub use transport::COMPACT_DIGEST_ACK_BYTES;
pub use transport::MESH_POOL_ALPN;
pub use transport::MESH_RELAY_PROTOCOL_ID;
pub use transport::MeshRelayPolicy;
pub use transport::PeerConnectionPool;
pub use transport::PeerPoolLimits;
pub use transport::RAFT_RUNTIME_ALPN;
pub use transport::RaftTransportBindConfig;
pub use wire::ClusterKey;
pub use wire::GenesisSeedPayload;
pub use wire::MAX_FRAME_BYTES;
pub use wire::MAX_SNAPSHOT_BYTES;
pub use wire::MIN_SECRET_BYTES;
