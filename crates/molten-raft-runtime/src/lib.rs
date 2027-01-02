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
mod member;
mod naming;
mod network;
mod protocol;
#[path = "multiraft/mod.rs"]
mod sharded;
mod storage;

#[cfg(test)]
mod tests;

mod surfaces {
    pub use molten_raft_core;

    pub mod coordination {
        pub use crate::control::*;
    }
    pub mod identity {
        pub use crate::naming::*;
    }
    pub mod multiraft {
        pub use crate::sharded::*;
    }
    pub mod node {
        pub use crate::member::*;
    }
    pub mod store {
        pub use crate::storage::*;
    }
    pub mod transport {
        pub use crate::network::*;
    }
    pub mod wire {
        pub use crate::protocol::*;
    }
}

mod coord_exports {
    pub use crate::control::CoordinationBackendError;
    pub use crate::control::CoordinationCommand;
    pub use crate::control::CoordinationDenial;
    pub use crate::control::CoordinationExecutionMode;
    pub use crate::control::CoordinationOutcome;
    pub use crate::control::CoordinationReadReceipt;
    pub use crate::control::LocalOnlyCoordinationBackend;
    pub use crate::control::LocalOnlyReadMode;
    pub use crate::control::ReplicatedCoordinationBackend;
    pub use crate::control::ReplicatedCoordinationStateMachine;
}

mod group_exports {
    pub use crate::naming::ClusterNodeIdentity;
    pub use crate::naming::RefDomain;
    pub use crate::naming::content_ref_bytes;
    pub use crate::naming::labeled_ref;
    pub use crate::sharded::GroupClusterManager;
    pub use crate::sharded::GroupConfig;
    pub use crate::sharded::GroupHostError;
    pub use crate::sharded::GroupReconfigReceipt;
    pub use crate::sharded::LearnerCatchUpReceipt;
    pub use crate::sharded::LearnerSnapshotBundle;
    pub use crate::sharded::ReconfigAuthorization;
    pub use crate::sharded::ScopedWireFrame;
}

mod member_exports {
    pub use crate::member::AppliedCommand;
    pub use crate::member::BootstrapMode;
    pub use crate::member::CommitOutcome;
    pub use crate::member::ConsensusNode;
    pub use crate::member::ConsensusNodeConfig;
    pub use crate::member::NetworkIsolation;
    pub use crate::member::NodeError;
    pub use crate::member::NodeTelemetry;
    pub use crate::member::RaftStateMachine;
    pub use crate::member::ReadBarrierOutcome;
    pub use crate::member::TermFence;
}

mod member_input_exports {
    pub use crate::member::ApplyMetadata;
    pub use crate::member::FenceExpectation;
}

mod storage_exports {
    pub use crate::storage::AtomicSnapshotWrite;
    pub use crate::storage::DEFAULT_REDB_CACHE_BYTES;
    pub use crate::storage::GenesisSeedParts;
    pub use crate::storage::GroupNamespaceStore;
    pub use crate::storage::GroupRedbStore;
    pub use crate::storage::GroupStepBatch;
    pub use crate::storage::LoadedGroupState;
    pub use crate::storage::LogStepBatch;
    pub use crate::storage::LogSuffixRetention;
    pub use crate::storage::PersistedHardState;
    pub use crate::storage::RedbLogStore;
}

mod network_exports {
    pub use crate::network::COMPACT_DIGEST_ACK_BYTES;
    pub use crate::network::MESH_POOL_ALPN;
    pub use crate::network::MESH_RELAY_PROTOCOL_ID;
    pub use crate::network::MeshRelayPolicy;
    pub use crate::network::PeerConnectionPool;
    pub use crate::network::PeerPoolLimits;
    pub use crate::network::PeerTransportBindConfig;
    pub use crate::network::RAFT_RUNTIME_ALPN;
}

mod wire_exports {
    pub use crate::protocol::ClusterKey;
    pub use crate::protocol::GenesisSeedPayload;
    pub use crate::protocol::MAX_FRAME_BYTES;
    pub use crate::protocol::MAX_SNAPSHOT_BYTES;
    pub use crate::protocol::MIN_SECRET_BYTES;
}

pub use self::coord_exports::*;
pub use self::group_exports::*;
pub use self::member_exports::*;
pub use self::member_input_exports::*;
pub use self::network_exports::*;
pub use self::storage_exports::*;
pub use self::surfaces::*;
pub use self::wire_exports::*;
