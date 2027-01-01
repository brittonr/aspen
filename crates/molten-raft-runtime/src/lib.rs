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

#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]

#[cfg(not(any(feature = "iroh-relay", feature = "no-reqwest")))]
compile_error!("molten-raft-runtime requires either feature `iroh-relay` or `no-reqwest`");

#[path = "coordination/mod.rs"]
mod control;
pub mod coordination {
    pub use crate::control::*;
}
pub mod identity {
    pub use crate::naming::*;
}
mod member;
pub mod multiraft {
    pub use crate::sharded::*;
}
mod naming;
mod network;
pub mod node {
    pub use crate::member::*;
}
mod protocol;
#[path = "multiraft/mod.rs"]
mod sharded;
mod storage;
pub mod store {
    pub use crate::storage::*;
}
pub mod transport {
    pub use crate::network::*;
}
pub mod wire {
    pub use crate::protocol::*;
}

#[cfg(test)]
mod tests;

pub use coordination::CoordinationBackendError;
pub use coordination::CoordinationCommand;
pub use coordination::CoordinationDenial;
pub use coordination::CoordinationExecutionMode;
pub use coordination::CoordinationOutcome;
pub use coordination::CoordinationReadReceipt;
pub use coordination::LocalOnlyCoordinationBackend;
pub use coordination::LocalOnlyReadMode;
pub use coordination::ReplicatedCoordinationBackend;
pub use coordination::ReplicatedCoordinationStateMachine;
pub use identity::ClusterNodeIdentity;
pub use identity::content_ref_bytes;
pub use identity::labeled_ref;
pub use molten_raft_core;
pub use multiraft::GroupClusterManager;
pub use multiraft::GroupConfig;
pub use multiraft::GroupHostError;
pub use multiraft::GroupReconfigReceipt;
pub use multiraft::LearnerCatchUpReceipt;
pub use multiraft::LearnerSnapshotBundle;
pub use multiraft::ReconfigAuthorization;
pub use multiraft::ScopedWireFrame;
pub use node::AppliedCommand;
pub use node::BootstrapMode;
pub use node::CommitOutcome;
pub use node::ConsensusNode;
pub use node::ConsensusNodeConfig;
pub use node::NetworkIsolation;
pub use node::NodeError;
pub use node::NodeTelemetry;
pub use node::RaftStateMachine;
pub use node::ReadBarrierOutcome;
pub use node::TermFence;
pub use store::AtomicSnapshotWrite;
pub use store::DEFAULT_REDB_CACHE_BYTES;
pub use store::GroupNamespaceStore;
pub use store::GroupRedbStore;
pub use store::GroupStepBatch;
pub use store::LoadedGroupState;
pub use store::LogStepBatch;
pub use store::LogSuffixRetention;
pub use store::PersistedHardState;
pub use store::RedbLogStore;
pub use transport::COMPACT_DIGEST_ACK_BYTES;
pub use transport::MESH_POOL_ALPN;
pub use transport::MESH_RELAY_PROTOCOL_ID;
pub use transport::MeshRelayPolicy;
pub use transport::PeerConnectionPool;
pub use transport::PeerPoolLimits;
pub use transport::PeerTransportBindConfig;
pub use transport::RAFT_RUNTIME_ALPN;
pub use wire::ClusterKey;
pub use wire::GenesisSeedPayload;
pub use wire::MAX_FRAME_BYTES;
pub use wire::MAX_SNAPSHOT_BYTES;
pub use wire::MIN_SECRET_BYTES;
