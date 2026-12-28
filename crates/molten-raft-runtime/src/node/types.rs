//! Public configuration, state-machine trait, error, fencing, and telemetry types for
//! [`super::RaftNode`].

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use molten_raft_core::model::ReadMode;
use serde::Serialize;

use crate::transport::MeshRelayPolicy;
use crate::wire::ClusterKey;

/// Cluster bootstrap policy for fresh voters at Raft genesis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BootstrapMode {
    /// Every fresh voter is immediately eligible to campaign and form quorum (default).
    #[default]
    Immediate,
    /// Single-node-to-cluster cutover mode: only the designated seed (`is_seed == true`)
    /// may campaign at genesis; empty followers (`is_seed == false`) wait until the seed
    /// node replicates its genesis snapshot before initiating elections or applying commands.
    GenesisSeed { is_seed: bool },
}

/// Active leader fencing token derived from the current term's committed leader no-op entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TermFence {
    pub term: u64,
    pub term_start_index: u64,
    pub token: u64,
    pub commit_receipt_ref: String,
}

/// Errors produced by [`super::RaftNode`] and its storage/transport adapters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuntimeError {
    Config(String),
    Storage(String),
    Transport(String),
    Codec(String),
    Unauthenticated(String),
    NotLeader {
        node_id: String,
        term: u64,
        leader_hint: Option<String>,
    },
    LeaderNotReady {
        term: u64,
    },
    QuorumUnavailable {
        term: u64,
    },
    StaleFence {
        presented: u64,
        current: u64,
    },
    UnknownFence {
        presented: u64,
        current: u64,
    },
    LeadershipLost {
        term: u64,
        log_index: u64,
    },
    UnsupportedReadMode {
        mode: ReadMode,
        reason: String,
    },
    Timeout(String),
    ShuttingDown,
    Apply(String),
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Config(msg) => write!(f, "raft runtime config error: {msg}"),
            Self::Storage(msg) => write!(f, "raft runtime storage error: {msg}"),
            Self::Transport(msg) => write!(f, "raft runtime transport error: {msg}"),
            Self::Codec(msg) => write!(f, "raft runtime codec error: {msg}"),
            Self::Unauthenticated(msg) => write!(f, "raft runtime unauthenticated frame: {msg}"),
            Self::NotLeader {
                node_id,
                term,
                leader_hint,
            } => write!(
                f,
                "{node_id} is not the term-{term} leader (hint: {})",
                leader_hint.as_deref().unwrap_or("none")
            ),
            Self::LeaderNotReady { term } => {
                write!(f, "term-{term} leader has not committed its term-start entry")
            }
            Self::QuorumUnavailable { term } => write!(f, "term-{term} leader lost quorum contact"),
            Self::StaleFence { presented, current } => {
                write!(f, "stale fencing token {presented} (current fence is {current})")
            }
            Self::UnknownFence { presented, current } => {
                write!(f, "unknown fencing token {presented} (current fence is {current})")
            }
            Self::LeadershipLost { term, log_index } => {
                write!(f, "leadership of term {term} lost before entry {log_index} applied")
            }
            Self::UnsupportedReadMode { mode, reason } => {
                write!(f, "raft read mode {mode:?} denied: {reason}")
            }
            Self::Timeout(msg) => write!(f, "raft runtime timeout: {msg}"),
            Self::ShuttingDown => f.write_str("raft runtime is shutting down"),
            Self::Apply(msg) => write!(f, "raft runtime state machine error: {msg}"),
        }
    }
}

impl std::error::Error for RuntimeError {}

/// Replicated state-machine callbacks invoked in strict Raft commit order.
pub trait RaftStateMachine: Send + Sync + 'static {
    /// Apply one committed client command payload and return an opaque response payload.
    fn apply(&self, log_index: u64, term: u64, fencing_token: u64, payload: &[u8]) -> Result<Vec<u8>, String>;

    /// Capture a consistent snapshot image of the local state machine.
    fn create_snapshot(&self) -> Result<Vec<u8>, String>;

    /// Atomically replace local state machine state from a verified snapshot image.
    fn install_snapshot(&self, last_included_index: u64, last_included_term: u64, bytes: &[u8]) -> Result<(), String>;
}

/// Configuration for starting one [`super::RaftNode`] voter.
#[derive(Clone, Debug)]
pub struct RaftNodeConfig {
    pub group_name: String,
    pub command_schema: String,
    pub node_id: String,
    pub listen_addr: SocketAddr,
    pub peers: BTreeMap<String, SocketAddr>,
    pub key: ClusterKey,
    /// Optional durable state directory (`dir/raft.redb`). When `None`, uses Redb's
    /// `InMemoryBackend`.
    pub state_dir: Option<PathBuf>,
    pub tick: Duration,
    pub commit_timeout: Duration,
    pub snapshot_threshold: usize,
    pub preferred_leader: Option<String>,
    /// Bootstrap policy for fresh voters at Raft genesis.
    pub bootstrap_mode: BootstrapMode,
    /// When `true`, an empty Redb store enters `RebuildCause::EmptyStart`
    /// so a wiped disk rebuilds from peers before voting again.
    pub rebuild_on_empty: bool,
    /// Explicit, validated relay roaming policy (`Disabled` for direct LAN fast-path or
    /// `SelfHosted { relay_urls }` for NAT/WAN traversal via `mesh-relay-v1`).
    pub relay_policy: MeshRelayPolicy,
}

/// Receipt of one completed Raft read barrier (`ReadMode::Linearizable` or `ReadMode::LocalStale`).
// r[impl molten.coordination.replicated_raft_backend]
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ReadBarrierOutcome {
    pub node_id: String,
    pub term: u64,
    pub mode: String,
    pub observed_index: u64,
}

/// Receipt of one committed and locally applied client command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CommitOutcome {
    pub leader_node: String,
    pub term: u64,
    pub log_index: u64,
    pub fencing_token: u64,
    pub commit_receipt_ref: String,
    pub command_ref: String,
    pub response: Vec<u8>,
}

/// Summary of a recently applied entry kept in telemetry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AppliedCommand {
    pub log_index: u64,
    pub term: u64,
    pub fencing_token: u64,
    pub command_ref: String,
}

/// Live consensus and transport telemetry exported by [`super::RaftNode::telemetry`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RaftTelemetry {
    pub node_id: String,
    pub listen: String,
    pub voters: Vec<String>,
    pub peer_count: usize,
    pub quorum_size: usize,
    pub role: String,
    pub lifecycle: String,
    pub term: u64,
    pub leader_id: Option<String>,
    pub preferred_leader: Option<String>,
    pub tick_ms: u64,
    pub commit_index: u64,
    pub last_log_index: u64,
    pub has_quorum: bool,
    pub leader_ready: bool,
    pub seeded: bool,
    pub fencing_token: Option<u64>,
    pub term_start_index: Option<u64>,
    pub term_start_entry_ref: Option<String>,
    pub highest_fencing_token: u64,
    pub applied_commits: u64,
    pub snapshots_installed: u64,
    pub pre_vote_active: bool,
    pub rebuilding: bool,
    pub isolated: bool,
    pub peer_frames_received: u64,
    pub peer_frames_rejected: u64,
    pub peer_frames_dropped: u64,
    pub frames_unauthenticated: u64,
    pub leadership_transfers_sent: u64,
    pub leadership_transfers_accepted: u64,
    pub last_error: Option<String>,
}

/// Monotonic fencing token encoding `(term << 32) | log_index`, bounded and checked.
pub fn compute_fencing_token(term: u64, index: u64) -> Result<u64, RuntimeError> {
    if term == 0 || term > u64::from(u32::MAX) || index > u64::from(u32::MAX) {
        return Err(RuntimeError::Apply(format!(
            "fencing token components out of u32 bounds: term={term} index={index}"
        )));
    }
    Ok((term << 32) | index)
}
