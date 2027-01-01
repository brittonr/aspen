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
pub use handle::ConsensusNode;
pub use handle::NetworkIsolation;
pub use types::AppliedCommand;
pub use types::BootstrapMode;
pub use types::CommitOutcome;
pub use types::ConsensusNodeConfig;
pub use types::NodeError;
pub use types::NodeTelemetry;
pub use types::RaftStateMachine;
pub use types::ReadBarrierOutcome;
pub use types::TermFence;
pub use types::compute_fencing_token;
