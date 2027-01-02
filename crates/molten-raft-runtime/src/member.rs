//! Live `ConsensusNode` orchestrating `molten-raft-core` transitions over `RedbLogStore`
//! and `IrohPeerTransport`, with Pre-Vote (§9.6), disk-loss rebuild, preferred-leader
//! §3.10 `TransferLeadership`, and monotonic `molten-coordination-core` fencing tokens.

mod backend;
mod handle;
mod looping;
mod metrics;
mod recovery;
mod types;

#[cfg(test)]
mod tests;

const SERVICE_GENERATION: u64 = 1;
const CONFIG_EPOCH: u64 = 1;
const FENCING_EPOCH: u64 = 1;
const HEARTBEAT_TICKS: u64 = 2;
const ELECTION_MIN_TICKS: u64 = 6;
const ELECTION_MAX_TICKS: u64 = 12;
const EFFECT_LIMIT: usize = 32;
const REQUEST_RETENTION: u64 = 2_048;
const TRANSFER_STABILIZE_TICKS: u64 = 10;
const TRANSFER_COOLDOWN_TICKS: u64 = 40;
const COMMAND_CHANNEL_CAPACITY: usize = 256;

#[cfg(test)]
use backend::RaftStorageBackend;
#[cfg(test)]
use backend::RaftTransportBackend;
mod handle_exports {
    pub use super::handle::ConsensusNode;
    pub use super::handle::FenceExpectation;
    pub use super::handle::NetworkIsolation;
}

mod type_exports {
    pub use super::types::AppliedCommand;
    pub use super::types::ApplyMetadata;
    pub use super::types::BootstrapMode;
    pub use super::types::CommitOutcome;
    pub use super::types::ConsensusNodeConfig;
    pub use super::types::NodeError;
    pub use super::types::NodeTelemetry;
    pub use super::types::RaftStateMachine;
    pub use super::types::ReadBarrierOutcome;
    pub use super::types::TermFence;
    pub use super::types::compute_fencing_token;
}

pub use self::handle_exports::*;
pub use self::type_exports::*;
