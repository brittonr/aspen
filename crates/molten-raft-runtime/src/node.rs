//! Live `RaftNode` orchestrating `molten-raft-core` transitions over `RedbRaftStore`
//! and `IrohRaftTransport`, with Pre-Vote (§9.6), disk-loss rebuild, preferred-leader
//! §3.10 `TransferLeadership`, and monotonic `molten-coordination-core` fencing tokens.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;

use molten_raft_core::admission::MembershipBinding;
use molten_raft_core::admission::initial_state;
use molten_raft_core::admission::validate_membership;
use molten_raft_core::admission::validate_profile;
use molten_raft_core::identity::ReplicaIdentity as _;
use molten_raft_core::model::MAX_REPLICA_LOG_ENTRIES;
use molten_raft_core::model::MAX_REPLICA_MESSAGE_ENTRIES;
use molten_raft_core::model::Message;
use molten_raft_core::model::ProposalDisposition;
use molten_raft_core::model::ReplicaEffect;
use molten_raft_core::model::ReplicaEvent;
use molten_raft_core::model::ReplicaLifecycle;
use molten_raft_core::model::ReplicaMessageEnvelope;
use molten_raft_core::model::ReplicaProfile;
use molten_raft_core::model::ReplicaRejoin;
use molten_raft_core::model::ReplicaRole;
use molten_raft_core::model::ReplicaSnapshot;
use molten_raft_core::model::ReplicaState;
use molten_raft_core::model::ReplicatedEntry;
use molten_raft_core::model::StaticMembership;
use molten_raft_core::model::StaticVoterCount;
use molten_raft_core::transition::apply_replica_event;
use molten_raft_core::transition::begin_rebuild;
use molten_raft_core::transition::is_cut_off_leader;
use molten_raft_core::transition::is_snapshot_due;
use molten_raft_core::transition::validate_recovered_replica_state;
use serde::Serialize;
use tokio::sync::mpsc;
use tokio::sync::oneshot;

use crate::identity::MoltenRaftIdentity;
use crate::identity::content_ref_bytes;
use crate::identity::labeled_ref;
use crate::store::AtomicSnapshotWrite;
use crate::store::PersistedHardState;
use crate::store::PersistedRebuildCause;
use crate::store::RaftStepBatch;
use crate::store::RedbRaftStore;
use crate::transport::IrohRaftTransport;
use crate::transport::MeshRelayPolicy;
use crate::transport::PeerPoolLimits;
use crate::transport::RaftTransportBindConfig;
use crate::transport::TransportCounters;
use crate::wire::ClusterKey;
use crate::wire::GenesisSeedPayload;
use crate::wire::RuntimeFrame;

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

/// Errors produced by [`RaftNode`] and its storage/transport adapters.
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

/// Configuration for starting one [`RaftNode`] voter.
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

/// Live consensus and transport telemetry exported by [`RaftNode::telemetry`].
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

enum DriverCommand {
    Propose {
        expected_fence: Option<(u64, u64)>,
        request_ref: String,
        payload: Vec<u8>,
        reply: oneshot::Sender<Result<CommitOutcome, RuntimeError>>,
    },
    TransferLeadership {
        target_id: String,
        reply: oneshot::Sender<Result<(), RuntimeError>>,
    },
    Shutdown {
        ack: oneshot::Sender<()>,
    },
}

struct SharedTelemetry {
    snapshot: Mutex<RaftTelemetry>,
}

/// Handle to a running Aspen Iroh + Redb Raft voter.
pub struct RaftNode {
    local_addr: SocketAddr,
    cmd_tx: mpsc::Sender<DriverCommand>,
    telemetry: Arc<SharedTelemetry>,
    isolated: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
}

impl std::fmt::Debug for RaftNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RaftNode").field("local_addr", &self.local_addr).finish()
    }
}

impl RaftNode {
    /// Start a live Raft voter backed by `molten-raft-core`, Redb, and Iroh QUIC.
    pub async fn start(config: RaftNodeConfig, state_machine: Arc<dyn RaftStateMachine>) -> Result<Self, RuntimeError> {
        let mut all_voters: BTreeSet<String> = config.peers.keys().cloned().collect();
        all_voters.insert(config.node_id.clone());
        let voter_list: Vec<String> = all_voters.into_iter().collect();
        let voter_count = match voter_list.len() {
            3 => StaticVoterCount::Three,
            5 => StaticVoterCount::Five,
            other => {
                return Err(RuntimeError::Config(format!("molten-raft-core requires 3 or 5 voters, got {other}")));
            }
        };

        if let Some(pref) = &config.preferred_leader
            && !voter_list.contains(pref)
        {
            return Err(RuntimeError::Config(format!("preferred_leader '{pref}' is not in voter set")));
        }

        let group_binding_ref = labeled_ref("molten-raft-group", &config.group_name);
        let membership_ref = labeled_ref("molten-raft-membership", &voter_list.join(","));
        let command_schema_ref = labeled_ref("molten-raft-command-schema", &config.command_schema);

        let profile = ReplicaProfile {
            profile_ref: labeled_ref("profile", &config.group_name),
            group_binding_ref: group_binding_ref.clone(),
            service_generation: SERVICE_GENERATION,
            protocol_ref: labeled_ref("protocol", "molten-raft-runtime-v1"),
            durable_log_ref: labeled_ref("durable-log", &config.node_id),
            snapshot_store_ref: labeled_ref("snapshot-store", &config.node_id),
            timer_profile_ref: labeled_ref("timer", &config.group_name),
            entropy_profile_ref: labeled_ref("entropy", &config.node_id),
            placement_ref: labeled_ref("placement", &config.node_id),
            fencing_ref: labeled_ref("fencing", &config.group_name),
            supervision_ref: labeled_ref("supervision", &config.group_name),
            resource_profile_ref: labeled_ref("resource", &config.group_name),
            fencing_epoch: FENCING_EPOCH,
            heartbeat_ticks: HEARTBEAT_TICKS,
            election_min_ticks: ELECTION_MIN_TICKS,
            election_max_ticks: ELECTION_MAX_TICKS,
            max_log_entries: MAX_REPLICA_LOG_ENTRIES,
            snapshot_threshold_entries: config.snapshot_threshold.clamp(1, MAX_REPLICA_LOG_ENTRIES.saturating_sub(1)),
            request_retention_entries: REQUEST_RETENTION,
            max_message_entries: MAX_REPLICA_MESSAGE_ENTRIES,
            max_effects_per_step: EFFECT_LIMIT,
        };
        validate_profile(&profile, voter_count)
            .map_err(|err| RuntimeError::Config(format!("invalid profile: {err:?}")))?;

        let binding = MembershipBinding {
            membership_ref: &membership_ref,
            config_epoch: CONFIG_EPOCH,
            voter_count,
        };
        let membership = validate_membership(
            &config.node_id,
            StaticMembership {
                membership_ref: membership_ref.clone(),
                config_epoch: CONFIG_EPOCH,
                voters: voter_list.clone(),
            },
            &binding,
        )
        .map_err(|err| RuntimeError::Config(format!("invalid membership: {err:?}")))?;

        let store = match &config.state_dir {
            Some(dir) => RedbRaftStore::open(dir)?,
            None => RedbRaftStore::in_memory()?,
        };
        let loaded = store.load_metadata()?;
        let identity = MoltenRaftIdentity;

        let mut replica = initial_state(config.node_id.clone(), membership, profile, &identity)
            .map_err(|err| RuntimeError::Config(format!("init replica state: {err:?}")))?;

        let payloads = loaded.payloads;
        let has_genesis_seed = loaded.has_genesis_seed;
        let mut highest_fencing_token: u64 = 0;
        let mut applied_commits: u64 = 0;
        let mut term_fence: Option<TermFence> = None;

        let (initial_seeded, is_bootstrap_seed) = match config.bootstrap_mode {
            BootstrapMode::Immediate => (true, false),
            BootstrapMode::GenesisSeed { is_seed } => (is_seed, is_seed),
        };
        let mut seeded = initial_seeded;
        let mut bootstrap_seed = is_bootstrap_seed;
        let mut needs_genesis_snapshot = is_bootstrap_seed;

        if let Some(hard) = loaded.hard_state {
            replica.current_term = hard.current_term;
            replica.voted_for = hard.voted_for;
            replica.commit_index = hard.commit_index;
            replica.last_applied = hard.last_applied;
            highest_fencing_token = hard.highest_fencing_token;
            applied_commits = hard.applied_commits;
            replica.log = loaded.log;
            if let Some(snap) = loaded.snapshot {
                replica.snapshot = Some(snap);
            }
            seeded = match config.bootstrap_mode {
                BootstrapMode::Immediate => true,
                BootstrapMode::GenesisSeed { is_seed } => {
                    hard.seeded || is_seed || replica.snapshot.is_some() || has_genesis_seed
                }
            };
            bootstrap_seed = hard.is_bootstrap_seed || is_bootstrap_seed;
            needs_genesis_snapshot = bootstrap_seed && replica.snapshot.is_none() && !has_genesis_seed;
            if let (Some(start_index), Some(entry_ref), Some(token)) =
                (hard.term_start_index, hard.term_start_entry_ref, hard.term_fencing_token)
            {
                term_fence = Some(TermFence {
                    term: replica.current_term,
                    term_start_index: start_index,
                    token,
                    commit_receipt_ref: entry_ref,
                });
            }
            // Advance last_applied to commit_index before rebuilding completed_requests so
            // any crash-window committed-but-unapplied entries are replayed synchronously below.
            replica.last_applied = replica.last_applied.max(replica.commit_index);
            // Rebuild bounded idempotency window from recovered snapshot + applied log suffix.
            let window_floor =
                replica.last_applied.saturating_sub(replica.profile.request_retention_entries).saturating_add(1);
            let mut completed = BTreeMap::new();
            if let Some(snap) = &replica.snapshot {
                for (req, idx) in &snap.completed_requests {
                    if *idx >= window_floor && *idx <= replica.last_applied {
                        completed.insert(req.clone(), *idx);
                    }
                }
            }
            for entry in &replica.log {
                if !entry.is_leader_noop() && entry.index >= window_floor && entry.index <= replica.last_applied {
                    completed.insert(entry.request_ref.clone(), entry.index);
                }
            }
            replica.completed_requests = completed;
            // Refresh active election timer ref for recovered term/sequence.
            replica.active_election_timer_ref = identity
                .election_timer_ref(&molten_raft_core::identity::ElectionTimer {
                    group_binding_ref: &replica.profile.group_binding_ref,
                    node_id: &replica.node_id,
                    service_generation: replica.profile.service_generation,
                    term: replica.current_term,
                    sequence: replica.election_timer_sequence,
                })
                .map_err(|err| RuntimeError::Storage(format!("timer ref: {err:?}")))?;
            if let Some(cause) = hard.rebuild_cause {
                let round_ref = labeled_ref("rebuild", &format!("{}-{}", config.node_id, replica.current_term));
                replica = begin_rebuild(&replica, cause.into(), round_ref, &identity)
                    .map_err(|err| RuntimeError::Storage(format!("resume rebuild: {err:?}")))?;
            } else {
                validate_recovered_replica_state(&replica, &identity)
                    .map_err(|err| RuntimeError::Storage(format!("validate recovered state: {err:?}")))?;
            }
        } else if config.rebuild_on_empty {
            let round_ref = labeled_ref("rebuild-empty", &config.node_id);
            replica = begin_rebuild(&replica, molten_raft_core::model::RebuildCause::EmptyStart, round_ref, &identity)
                .map_err(|err| RuntimeError::Storage(format!("begin empty rebuild: {err:?}")))?;
        }

        // Restore recovered snapshot on demand (dropping bytes immediately) and replay
        // any committed log suffix above it into the state machine.
        let mut restored_through = 0_u64;
        if let Some(snap) = &replica.snapshot {
            let bytes = store.load_snapshot_bytes()?.ok_or_else(|| {
                RuntimeError::Storage("missing persisted snapshot bytes for recovered snapshot".to_owned())
            })?;
            state_machine
                .install_snapshot(snap.last_included_index, snap.last_included_term, &bytes)
                .map_err(RuntimeError::Apply)?;
            restore_snapshot_fence(&identity, snap, replica.current_term, &mut term_fence, &mut highest_fencing_token);
            restored_through = snap.last_included_index;
        }
        let mut replay_term_fence = term_fence.clone();
        for entry in &replica.log {
            if entry.index <= restored_through || entry.index > replica.commit_index {
                continue;
            }
            if entry.is_leader_noop() {
                if let Ok(token) = compute_fencing_token(entry.term, entry.index)
                    && let Ok(entry_ref) = identity.entry_ref(entry)
                {
                    highest_fencing_token = highest_fencing_token.max(token);
                    replay_term_fence = Some(TermFence {
                        term: entry.term,
                        term_start_index: entry.index,
                        token,
                        commit_receipt_ref: entry_ref,
                    });
                }
                continue;
            }
            let fence = replay_term_fence
                .as_ref()
                .filter(|f| f.term == entry.term)
                .map(|f| f.token)
                .map_or_else(|| compute_fencing_token(entry.term, entry.index), Ok)?;
            let Some(bytes) = payloads.get(&entry.command_ref) else {
                return Err(RuntimeError::Storage(format!(
                    "missing recovered payload for entry {} ({})",
                    entry.index, entry.command_ref
                )));
            };
            let _ = state_machine.apply(entry.index, entry.term, fence, bytes).map_err(RuntimeError::Apply)?;
        }
        if term_fence.is_none() {
            term_fence = replay_term_fence;
        }

        let isolated = Arc::new(AtomicBool::new(false));
        let shutdown = Arc::new(AtomicBool::new(false));

        let (transport, ingress_rx) = IrohRaftTransport::bind_with_relay_policy(RaftTransportBindConfig {
            node_id: &config.node_id,
            bind_addr: config.listen_addr,
            peer_addrs: &config.peers,
            key: config.key.clone(),
            relay_policy: &config.relay_policy,
            pool_limits: PeerPoolLimits::default(),
            isolated: Arc::clone(&isolated),
            shutdown: Arc::clone(&shutdown),
        })
        .await?;
        let local_addr = transport.local_addr();
        let counters = Arc::clone(transport.counters());

        let deprioritized = config.preferred_leader.as_deref().is_some_and(|pref| pref != config.node_id);
        let initial_election_ticks = deterministic_election_ticks(&voter_list, cmd_tx_seed(local_addr), deprioritized);

        let tick_ms = u64::try_from(config.tick.as_millis()).unwrap_or(u64::MAX);
        let initial_telemetry = build_telemetry(&TelemetryInput {
            replica: &replica,
            local_addr,
            preferred_leader: config.preferred_leader.as_deref(),
            tick_ms,
            seeded,
            needs_genesis_snapshot,
            term_fence: term_fence.as_ref(),
            highest_fencing_token,
            applied_commits,
            snapshots_installed: 0,
            transfers_sent: 0,
            transfers_accepted: 0,
            counters: &counters,
            isolated: &isolated,
            last_error: None,
        });
        let telemetry = Arc::new(SharedTelemetry {
            snapshot: Mutex::new(initial_telemetry),
        });

        let (cmd_tx, cmd_rx) = mpsc::channel(COMMAND_CHANNEL_CAPACITY);
        let verified_last_applied = replica.last_applied;

        let driver = RuntimeDriver {
            config,
            local_addr,
            tick_ms,
            command_schema_ref,
            identity,
            replica,
            store,
            transport,
            counters,
            state_machine,
            payloads,
            pending_snapshot_bytes: None,
            has_genesis_seed,
            seeded,
            is_bootstrap_seed: bootstrap_seed,
            needs_genesis_snapshot,
            peers_known_seeded: BTreeSet::new(),
            term_fence,
            highest_fencing_token,
            applied_commits,
            verified_last_applied,
            storage_halted: None,
            apply_halted: None,
            snapshots_installed: 0,
            transfers_sent: 0,
            transfers_accepted: 0,
            last_error: None,
            ticks_since_reset: 0,
            election_timeout_ticks: initial_election_ticks,
            heartbeat_ticks_elapsed: 0,
            non_preferred_leader_ticks: 0,
            transfer_cooldown_ticks: 0,
            pending_proposals: BTreeMap::new(),
            telemetry: Arc::clone(&telemetry),
            isolated: Arc::clone(&isolated),
            shutdown: Arc::clone(&shutdown),
        };

        tokio::spawn(driver.run(ingress_rx, cmd_rx));

        Ok(Self {
            local_addr,
            cmd_tx,
            telemetry,
            isolated,
            shutdown,
        })
    }

    /// Bound UDP socket address of this voter's Iroh endpoint.
    #[must_use]
    pub const fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Snapshot of current consensus and transport telemetry.
    #[must_use]
    pub fn telemetry(&self) -> RaftTelemetry {
        self.telemetry
            .snapshot
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
    }

    /// Propose a command payload through Raft and await quorum commit + local apply.
    pub async fn propose(
        &self,
        request_ref: String,
        payload: Vec<u8>,
        timeout: Duration,
    ) -> Result<CommitOutcome, RuntimeError> {
        self.propose_inner(None, request_ref, payload, timeout).await
    }

    /// Propose a command payload gated atomically on `(expected_term, expected_fence)`.
    pub async fn propose_fenced(
        &self,
        expected_term: u64,
        expected_fence: u64,
        request_ref: String,
        payload: Vec<u8>,
        timeout: Duration,
    ) -> Result<CommitOutcome, RuntimeError> {
        self.propose_inner(Some((expected_term, expected_fence)), request_ref, payload, timeout).await
    }

    async fn propose_inner(
        &self,
        expected_fence: Option<(u64, u64)>,
        request_ref: String,
        payload: Vec<u8>,
        timeout: Duration,
    ) -> Result<CommitOutcome, RuntimeError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.cmd_tx
            .send(DriverCommand::Propose {
                expected_fence,
                request_ref,
                payload,
                reply: reply_tx,
            })
            .await
            .map_err(|_| RuntimeError::ShuttingDown)?;
        tokio::time::timeout(timeout, reply_rx)
            .await
            .map_err(|_| RuntimeError::Timeout("timed out waiting for Raft commit".to_owned()))?
            .map_err(|_| RuntimeError::ShuttingDown)?
    }

    /// Request a Raft §3.10 leadership transfer to `target_id`.
    pub async fn transfer_leadership(&self, target_id: String) -> Result<(), RuntimeError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.cmd_tx
            .send(DriverCommand::TransferLeadership {
                target_id,
                reply: reply_tx,
            })
            .await
            .map_err(|_| RuntimeError::ShuttingDown)?;
        reply_rx.await.map_err(|_| RuntimeError::ShuttingDown)?
    }

    /// Isolate or reconnect this voter's peer network (for partition testing).
    pub fn set_isolated(&self, isolated: bool) {
        self.isolated.store(isolated, Ordering::Release);
    }

    /// Stop the voter gracefully and wait until its Iroh endpoint has closed and released its port.
    pub async fn shutdown(&self) {
        self.shutdown.store(true, Ordering::Release);
        let (ack_tx, ack_rx) = oneshot::channel();
        if self.cmd_tx.send(DriverCommand::Shutdown { ack: ack_tx }).await.is_ok() {
            let _ = tokio::time::timeout(Duration::from_secs(5), ack_rx).await;
        }
    }
}

fn cmd_tx_seed(addr: SocketAddr) -> u64 {
    let hash = blake3::hash(addr.to_string().as_bytes());
    let mut bytes = [0_u8; 8];
    bytes.copy_from_slice(&hash.as_bytes()[..8]);
    u64::from_le_bytes(bytes)
}

fn deterministic_election_ticks(voters: &[String], salt: u64, deprioritized: bool) -> u64 {
    let span = ELECTION_MAX_TICKS.saturating_sub(ELECTION_MIN_TICKS).saturating_add(1).max(1);
    let mix = salt.wrapping_add(u64::try_from(voters.len()).unwrap_or(3));
    let base = ELECTION_MIN_TICKS.saturating_add(mix % span);
    if deprioritized { base.saturating_mul(2) } else { base }
}

struct PendingProposal {
    term: u64,
    log_index: u64,
    reply: oneshot::Sender<Result<CommitOutcome, RuntimeError>>,
}

trait RaftStorageBackend {
    fn save_hard_state(&self, hard_state: &PersistedHardState) -> Result<(), RuntimeError>;
    fn persist_step_atomic(&self, batch: &RaftStepBatch<'_>) -> Result<(), RuntimeError>;
    fn load_snapshot_bytes(&self) -> Result<Option<Vec<u8>>, RuntimeError>;
    fn load_genesis_seed(&self) -> Result<Option<GenesisSeedPayload>, RuntimeError>;
    fn save_genesis_seed(&self, seed: &GenesisSeedPayload, hard_state: &PersistedHardState)
    -> Result<(), RuntimeError>;
    fn save_genesis_seed_parts(
        &self,
        snapshot_index: u64,
        snapshot_term: u64,
        application_state_ref: &str,
        bytes: &[u8],
        hard_state: &PersistedHardState,
    ) -> Result<(), RuntimeError>;
}

impl RaftStorageBackend for RedbRaftStore {
    fn save_hard_state(&self, hard_state: &PersistedHardState) -> Result<(), RuntimeError> {
        Self::save_hard_state(self, hard_state)
    }

    fn persist_step_atomic(&self, batch: &RaftStepBatch<'_>) -> Result<(), RuntimeError> {
        let _commits = Self::persist_step_atomic(self, batch)?;
        Ok(())
    }

    fn load_snapshot_bytes(&self) -> Result<Option<Vec<u8>>, RuntimeError> {
        Self::load_snapshot_bytes(self)
    }

    fn load_genesis_seed(&self) -> Result<Option<GenesisSeedPayload>, RuntimeError> {
        Self::load_genesis_seed(self)
    }

    fn save_genesis_seed(
        &self,
        seed: &GenesisSeedPayload,
        hard_state: &PersistedHardState,
    ) -> Result<(), RuntimeError> {
        Self::save_genesis_seed(self, seed, hard_state)
    }

    fn save_genesis_seed_parts(
        &self,
        snapshot_index: u64,
        snapshot_term: u64,
        application_state_ref: &str,
        bytes: &[u8],
        hard_state: &PersistedHardState,
    ) -> Result<(), RuntimeError> {
        Self::save_genesis_seed_parts(self, snapshot_index, snapshot_term, application_state_ref, bytes, hard_state)
    }
}

trait RaftTransportBackend {
    fn send(&self, frame: &RuntimeFrame);
}

impl RaftTransportBackend for IrohRaftTransport {
    fn send(&self, frame: &RuntimeFrame) {
        Self::send(self, frame);
    }
}

struct RuntimeDriver<S = RedbRaftStore, T = IrohRaftTransport> {
    config: RaftNodeConfig,
    local_addr: SocketAddr,
    tick_ms: u64,
    command_schema_ref: String,
    identity: MoltenRaftIdentity,
    replica: ReplicaState,
    store: S,
    transport: T,
    counters: Arc<TransportCounters>,
    state_machine: Arc<dyn RaftStateMachine>,
    payloads: BTreeMap<String, Vec<u8>>,
    /// Transient snapshot bytes held only during an in-flight snapshot create/install step
    /// and cleared immediately afterward so cold snapshot blobs never remain pinned in RAM.
    pending_snapshot_bytes: Option<Vec<u8>>,
    has_genesis_seed: bool,
    seeded: bool,
    is_bootstrap_seed: bool,
    needs_genesis_snapshot: bool,
    peers_known_seeded: BTreeSet<String>,
    term_fence: Option<TermFence>,
    highest_fencing_token: u64,
    applied_commits: u64,
    /// Last log index durably and successfully applied to `state_machine` (never advances on
    /// missing payload or `state_machine.apply` error).
    verified_last_applied: u64,
    /// Fenced halt state entered on any Raft §5.2/§5.4 persistence failure.
    storage_halted: Option<String>,
    /// Fenced halt state entered on any committed-entry apply failure or missing payload.
    apply_halted: Option<String>,
    snapshots_installed: u64,
    transfers_sent: u64,
    transfers_accepted: u64,
    last_error: Option<String>,
    ticks_since_reset: u64,
    election_timeout_ticks: u64,
    heartbeat_ticks_elapsed: u64,
    non_preferred_leader_ticks: u64,
    transfer_cooldown_ticks: u64,
    pending_proposals: BTreeMap<String, PendingProposal>,
    telemetry: Arc<SharedTelemetry>,
    isolated: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
}

impl RuntimeDriver<RedbRaftStore, IrohRaftTransport> {
    async fn run(mut self, mut ingress_rx: mpsc::Receiver<RuntimeFrame>, mut cmd_rx: mpsc::Receiver<DriverCommand>) {
        let mut ticker = tokio::time::interval(self.config.tick);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        // If starting in rebuilding mode, kick off initial recovery query immediately.
        if matches!(self.replica.rejoin, ReplicaRejoin::Rebuilding(_)) {
            let timer_ref = self.replica.active_election_timer_ref.clone();
            self.step(ReplicaEvent::ElectionTimeout { timer_ref });
        }
        self.publish_telemetry();

        let mut shutdown_ack: Option<oneshot::Sender<()>> = None;
        loop {
            if self.shutdown.load(Ordering::Acquire) {
                break;
            }
            tokio::select! {
                _ = ticker.tick() => {
                    self.on_tick();
                }
                maybe_frame = ingress_rx.recv() => {
                    match maybe_frame {
                        Some(frame) => self.on_frame(frame),
                        None => break,
                    }
                }
                maybe_cmd = cmd_rx.recv() => {
                    match maybe_cmd {
                        Some(DriverCommand::Propose { expected_fence, request_ref, payload, reply }) => {
                            self.on_propose(expected_fence, request_ref, payload, reply);
                        }
                        Some(DriverCommand::TransferLeadership { target_id, reply }) => {
                            let res = self.on_transfer_request(target_id);
                            let _ = reply.send(res);
                        }
                        Some(DriverCommand::Shutdown { ack }) => {
                            shutdown_ack = Some(ack);
                            break;
                        }
                        None => break,
                    }
                }
            }
            self.publish_telemetry();
        }
        self.replica.lifecycle = ReplicaLifecycle::Stopped;
        self.publish_telemetry();
        self.fail_all_pending(RuntimeError::ShuttingDown);
        self.transport.close().await;
        // Release Redb's exclusive database lock before acknowledging shutdown so
        // immediate restarts or store inspections never race `drop(self.store)`.
        drop(self.store);
        if let Some(ack) = shutdown_ack {
            let _ = ack.send(());
        }
    }
}

impl<S: RaftStorageBackend, T: RaftTransportBackend> RuntimeDriver<S, T> {
    fn halted_error(&self) -> Option<RuntimeError> {
        if let Some(ref reason) = self.storage_halted {
            return Some(RuntimeError::Storage(format!("raft storage halted: {reason}")));
        }
        if let Some(ref reason) = self.apply_halted {
            return Some(RuntimeError::Apply(format!("raft apply halted: {reason}")));
        }
        None
    }

    fn is_halted(&self) -> bool {
        self.storage_halted.is_some() || self.apply_halted.is_some()
    }

    fn halt_on_storage_error(&mut self, err: &RuntimeError) {
        let msg = err.to_string();
        self.storage_halted = Some(msg.clone());
        self.last_error = Some(msg);
        self.fail_all_pending(err.clone());
    }

    fn halt_on_apply_error(&mut self, msg: String) -> RuntimeError {
        let err = RuntimeError::Apply(msg.clone());
        self.apply_halted = Some(msg.clone());
        self.last_error = Some(msg);
        err
    }

    fn on_tick(&mut self) {
        if self.is_halted() {
            return;
        }
        if self.replica.role == ReplicaRole::Leader {
            self.heartbeat_ticks_elapsed = self.heartbeat_ticks_elapsed.saturating_add(1);
            if self.heartbeat_ticks_elapsed >= HEARTBEAT_TICKS {
                self.heartbeat_ticks_elapsed = 0;
                self.step(ReplicaEvent::HeartbeatTimeout);
            }
            self.maybe_transfer_to_preferred();
        } else {
            self.non_preferred_leader_ticks = 0;
            if !self.seeded {
                // Unseeded genesis followers must NEVER start an election before the bootstrap seed arrives.
                return;
            }
            self.ticks_since_reset = self.ticks_since_reset.saturating_add(1);
            if self.ticks_since_reset == ELECTION_MIN_TICKS && self.replica.is_leader_contact_fresh {
                self.step(ReplicaEvent::LeaderContactLapsed);
            }
            if self.ticks_since_reset >= self.election_timeout_ticks {
                self.ticks_since_reset = 0;
                self.reseed_election_timeout();
                let timer_ref = self.replica.active_election_timer_ref.clone();
                self.step(ReplicaEvent::ElectionTimeout { timer_ref });
            }
        }
        if self.transfer_cooldown_ticks > 0 {
            self.transfer_cooldown_ticks = self.transfer_cooldown_ticks.saturating_sub(1);
        }
    }

    fn maybe_transfer_to_preferred(&mut self) {
        let Some(preferred) = self.config.preferred_leader.clone() else {
            return;
        };
        if preferred == self.replica.node_id || !self.leader_ready() {
            self.non_preferred_leader_ticks = 0;
            return;
        }
        if matches!(self.config.bootstrap_mode, BootstrapMode::GenesisSeed { .. })
            && !self.peers_known_seeded.contains(&preferred)
        {
            self.non_preferred_leader_ticks = 0;
            return;
        }
        self.non_preferred_leader_ticks = self.non_preferred_leader_ticks.saturating_add(1);
        if self.non_preferred_leader_ticks < TRANSFER_STABILIZE_TICKS || self.transfer_cooldown_ticks > 0 {
            return;
        }
        if self.on_transfer_request(preferred).is_ok() {
            self.transfer_cooldown_ticks = TRANSFER_COOLDOWN_TICKS;
        }
    }

    fn on_transfer_request(&mut self, target_id: String) -> Result<(), RuntimeError> {
        if let Some(err) = self.halted_error() {
            return Err(err);
        }
        if self.replica.role != ReplicaRole::Leader {
            return Err(RuntimeError::NotLeader {
                node_id: self.replica.node_id.clone(),
                term: self.replica.current_term,
                leader_hint: self.replica.leader_id.clone(),
            });
        }
        let transition =
            apply_replica_event(&self.replica, ReplicaEvent::TransferLeadership { target_id }, &self.identity)
                .map_err(|err| RuntimeError::Config(format!("transfer leadership denied: {err:?}")))?;
        let (persistence_effects, post_persist_effects) = partition_effects(transition.effects);
        if let Err(err) = self.execute_persistence_batch(&transition.next, persistence_effects) {
            self.halt_on_storage_error(&err);
            return Err(err);
        }
        self.replica = transition.next;
        self.replica.last_applied = self.verified_last_applied;
        for effect in post_persist_effects {
            if let ReplicaEffect::Send { ref envelope } = effect
                && matches!(envelope.message, Message::TimeoutNow { .. })
            {
                self.transfers_sent = self.transfers_sent.saturating_add(1);
            }
            self.execute_post_persist_effect(effect);
            if self.is_halted() {
                break;
            }
        }
        Ok(())
    }

    fn on_frame(&mut self, frame: RuntimeFrame) {
        if self.is_halted() {
            return;
        }
        if frame.sender_seeded {
            self.peers_known_seeded.insert(frame.envelope.from.clone());
        }

        if !self.seeded {
            if let Some(seed) = &frame.genesis_seed {
                let frame_term = match &frame.envelope.message {
                    Message::AppendEntries { term, .. } | Message::InstallSnapshot { term, .. } => *term,
                    _ => 0,
                };
                if frame_term >= self.replica.current_term {
                    match self.state_machine.install_snapshot(seed.snapshot_index, seed.snapshot_term, &seed.bytes) {
                        Ok(()) => {
                            let hard = self.hard_state_snapshot(
                                self.replica.current_term,
                                self.replica.voted_for.clone(),
                                matches!(self.replica.rejoin, ReplicaRejoin::Recovering(_)),
                            );
                            if let Err(err) = self.store.save_genesis_seed(seed, &hard) {
                                self.halt_on_storage_error(&err);
                                return;
                            }
                            self.seeded = true;
                            self.snapshots_installed = self.snapshots_installed.saturating_add(1);
                            self.has_genesis_seed = true;
                        }
                        Err(err) => {
                            self.last_error = Some(format!("genesis seed install failed: {err}"));
                            return;
                        }
                    }
                }
            }
            if !self.seeded {
                match &frame.envelope.message {
                    Message::PreVote { .. } | Message::RequestVote { .. }
                        if !frame.sender_seeded && !frame.bootstrap_seed =>
                    {
                        // Refuse voting for unseeded candidates before genesis bootstrap completes.
                        return;
                    }
                    Message::AppendEntries { entries, .. } if entries.iter().any(|entry| !entry.is_leader_noop()) => {
                        // Never accept or apply client commands onto an unseeded state machine.
                        return;
                    }
                    _ => {}
                }
            }
        }

        for (command_ref, bytes) in frame.command_payloads {
            self.payloads.insert(command_ref, bytes);
        }
        if let Some(bytes) = frame.snapshot_bytes {
            self.pending_snapshot_bytes = Some(bytes);
        }
        let is_timeout_now = matches!(frame.envelope.message, Message::TimeoutNow { .. });
        let before_role = self.replica.role;
        let before_term = self.replica.current_term;
        self.step(ReplicaEvent::Message {
            envelope: frame.envelope,
        });
        self.pending_snapshot_bytes = None;
        if is_timeout_now
            && before_role == ReplicaRole::Follower
            && self.replica.role == ReplicaRole::Candidate
            && self.replica.current_term > before_term
        {
            self.transfers_accepted = self.transfers_accepted.saturating_add(1);
        }
    }

    fn on_propose(
        &mut self,
        expected_fence: Option<(u64, u64)>,
        request_ref: String,
        payload: Vec<u8>,
        reply: oneshot::Sender<Result<CommitOutcome, RuntimeError>>,
    ) {
        if let Some(err) = self.halted_error() {
            let _ = reply.send(Err(err));
            return;
        }
        if self.replica.role != ReplicaRole::Leader {
            let _ = reply.send(Err(RuntimeError::NotLeader {
                node_id: self.replica.node_id.clone(),
                term: self.replica.current_term,
                leader_hint: self.replica.leader_id.clone(),
            }));
            return;
        }
        if !self.seeded
            || self.needs_genesis_snapshot
            || self.replica.quorum_confirmed_term != Some(self.replica.current_term)
        {
            let _ = reply.send(Err(RuntimeError::LeaderNotReady {
                term: self.replica.current_term,
            }));
            return;
        }
        let Some(active_fence) = self.term_fence.as_ref().filter(|f| f.term == self.replica.current_term) else {
            let _ = reply.send(Err(RuntimeError::LeaderNotReady {
                term: self.replica.current_term,
            }));
            return;
        };
        if is_cut_off_leader(&self.replica) {
            let _ = reply.send(Err(RuntimeError::QuorumUnavailable {
                term: self.replica.current_term,
            }));
            return;
        }
        if let Some((exp_term, exp_token)) = expected_fence {
            if exp_token < active_fence.token || exp_term < active_fence.term {
                let _ = reply.send(Err(RuntimeError::StaleFence {
                    presented: exp_token,
                    current: active_fence.token,
                }));
                return;
            }
            if exp_token > active_fence.token || exp_term > active_fence.term {
                let _ = reply.send(Err(RuntimeError::UnknownFence {
                    presented: exp_token,
                    current: active_fence.token,
                }));
                return;
            }
        }
        let next_index = self
            .replica
            .log
            .last()
            .map(|e| e.index)
            .or_else(|| self.replica.snapshot.as_ref().map(|s| s.last_included_index))
            .unwrap_or(0)
            .saturating_add(1);
        let command_ref = content_ref_bytes(&payload);
        self.payloads.insert(command_ref.clone(), payload);
        self.pending_proposals.insert(request_ref.clone(), PendingProposal {
            term: self.replica.current_term,
            log_index: next_index,
            reply,
        });
        self.step(ReplicaEvent::Propose {
            request_ref,
            command_ref,
            command_schema_ref: self.command_schema_ref.clone(),
        });
    }

    fn step(&mut self, event: ReplicaEvent) {
        if self.is_halted() {
            return;
        }
        let prev_role = self.replica.role;
        match apply_replica_event(&self.replica, event, &self.identity) {
            Ok(transition) => {
                // Raft §5.2/§5.4 persistence-before-send invariant:
                // Execute EVERY durability effect (`PersistHardState`, `PersistRebuildMarker`,
                // `PersistEntries`, `PersistCommit`, `PersistSnapshot`) against `transition.next`
                // BEFORE committing `self.replica = transition.next` and BEFORE executing any
                // `ReplicaEffect::Send` network frame. Any storage error aborts the step
                // immediately and fences this replica (`storage_halted`).
                let (persistence_effects, post_persist_effects) = partition_effects(transition.effects);
                if let Err(err) = self.execute_persistence_batch(&transition.next, persistence_effects) {
                    self.halt_on_storage_error(&err);
                    return;
                }

                self.replica = transition.next;
                // Keep `last_applied` pinned to the last verified applied index until
                // `ApplyCommitted` / `RestoreApplicationSnapshot` actually succeeds.
                self.replica.last_applied = self.verified_last_applied;
                if let Some(fence) = &self.term_fence
                    && fence.term < self.replica.current_term
                {
                    self.term_fence = None;
                }
                for effect in post_persist_effects {
                    self.execute_post_persist_effect(effect);
                    if self.is_halted() {
                        return;
                    }
                }
                if prev_role == ReplicaRole::Leader && self.replica.role != ReplicaRole::Leader {
                    self.peers_known_seeded.clear();
                    self.fail_pending_leadership_lost();
                }
                if !self.is_halted() {
                    self.maybe_create_snapshot();
                }
            }
            Err(error) => {
                self.last_error = Some(format!("raft transition denied: {error:?}"));
            }
        }
    }

    fn execute_persistence_batch(
        &mut self,
        next_replica: &ReplicaState,
        effects: Vec<ReplicaEffect>,
    ) -> Result<(), RuntimeError> {
        if effects.is_empty() {
            return Ok(());
        }
        let mut truncate_from: Option<u64> = None;
        let mut entries: Vec<ReplicatedEntry> = Vec::new();
        let mut snapshot_effect: Option<(ReplicaSnapshot, bool)> = None;
        let mut hard_state: Option<PersistedHardState> = None;

        for effect in effects {
            match effect {
                ReplicaEffect::PersistEntries {
                    truncate_from: tf,
                    entries: batch_entries,
                } => {
                    if let Some(idx) = tf {
                        truncate_from = Some(truncate_from.map_or(idx, |prev| prev.min(idx)));
                    }
                    entries.extend(batch_entries);
                }
                ReplicaEffect::FlushLog { .. } => {}
                ReplicaEffect::PersistSnapshot {
                    snapshot,
                    is_suffix_retained,
                } => {
                    snapshot_effect = Some((snapshot, is_suffix_retained));
                    hard_state = Some(self.hard_state_snapshot_for(
                        next_replica,
                        next_replica.current_term,
                        next_replica.voted_for.clone(),
                        matches!(next_replica.rejoin, ReplicaRejoin::Recovering(_)),
                    ));
                }
                ReplicaEffect::PersistHardState {
                    term,
                    voted_for,
                    is_recovery_required,
                } => {
                    hard_state =
                        Some(self.hard_state_snapshot_for(next_replica, term, voted_for, is_recovery_required));
                }
                ReplicaEffect::PersistRebuildMarker { .. } | ReplicaEffect::PersistCommit { .. } => {
                    hard_state = Some(self.hard_state_snapshot_for(
                        next_replica,
                        next_replica.current_term,
                        next_replica.voted_for.clone(),
                        matches!(next_replica.rejoin, ReplicaRejoin::Recovering(_)),
                    ));
                }
                _ => {}
            }
        }

        if truncate_from.is_none() && entries.is_empty() && snapshot_effect.is_none() && hard_state.is_none() {
            return Ok(());
        }

        let loaded_snapshot_bytes = if snapshot_effect.is_some() && self.pending_snapshot_bytes.is_none() {
            self.store.load_snapshot_bytes()?
        } else {
            None
        };

        let snapshot_write = match &snapshot_effect {
            Some((snapshot, retain_suffix)) => {
                let Some(bytes) = self.pending_snapshot_bytes.as_deref().or(loaded_snapshot_bytes.as_deref()) else {
                    return Err(RuntimeError::Storage(format!(
                        "cannot persist snapshot at index {}: snapshot bytes unavailable",
                        snapshot.last_included_index
                    )));
                };
                Some(AtomicSnapshotWrite {
                    snapshot,
                    bytes,
                    retain_suffix: *retain_suffix,
                })
            }
            None => None,
        };

        let batch = RaftStepBatch {
            truncate_from,
            entries: &entries,
            payloads: &self.payloads,
            snapshot: snapshot_write,
            hard_state: hard_state.as_ref(),
        };
        self.store.persist_step_atomic(&batch)?;

        if snapshot_effect.is_some() {
            let referenced: BTreeSet<String> = next_replica
                .log
                .iter()
                .filter(|entry| !entry.is_leader_noop())
                .map(|entry| entry.command_ref.clone())
                .collect();
            self.payloads.retain(|command_ref, _| referenced.contains(command_ref));
        }
        Ok(())
    }

    fn execute_post_persist_effect(&mut self, effect: ReplicaEffect) {
        match effect {
            ReplicaEffect::Send { envelope } => {
                self.send_envelope(envelope);
            }
            ReplicaEffect::ArmElectionTimer { .. } => {
                self.ticks_since_reset = 0;
                self.reseed_election_timeout();
            }
            ReplicaEffect::ArmHeartbeatTimer => {
                self.heartbeat_ticks_elapsed = 0;
            }
            ReplicaEffect::RestoreApplicationSnapshot { snapshot } => {
                let loaded_bytes = if self.pending_snapshot_bytes.is_none() {
                    match self.store.load_snapshot_bytes() {
                        Ok(bytes) => bytes,
                        Err(err) => {
                            self.halt_on_storage_error(&err);
                            return;
                        }
                    }
                } else {
                    None
                };
                if let Some(bytes) = self.pending_snapshot_bytes.as_deref().or(loaded_bytes.as_deref()) {
                    match self.state_machine.install_snapshot(
                        snapshot.last_included_index,
                        snapshot.last_included_term,
                        bytes,
                    ) {
                        Ok(()) => {
                            self.seeded = true;
                            self.snapshots_installed = self.snapshots_installed.saturating_add(1);
                            self.verified_last_applied = snapshot.last_included_index;
                            self.replica.last_applied = snapshot.last_included_index;
                            restore_snapshot_fence(
                                &self.identity,
                                &snapshot,
                                self.replica.current_term,
                                &mut self.term_fence,
                                &mut self.highest_fencing_token,
                            );
                            let hard = self.hard_state_snapshot(
                                self.replica.current_term,
                                self.replica.voted_for.clone(),
                                matches!(self.replica.rejoin, ReplicaRejoin::Recovering(_)),
                            );
                            if let Err(err) = self.store.save_hard_state(&hard) {
                                self.halt_on_storage_error(&err);
                            }
                        }
                        Err(err) => {
                            let _ = self.halt_on_apply_error(format!("install snapshot failed: {err}"));
                        }
                    }
                }
            }
            ReplicaEffect::ApplyCommitted { entries } => {
                let _ = self.apply_committed_entries(&entries);
            }
            ReplicaEffect::ProposalOutcome {
                request_ref,
                disposition,
                ..
            } => {
                if !matches!(disposition, ProposalDisposition::Committed)
                    && let Some(pending) = self.pending_proposals.remove(&request_ref)
                {
                    let err = match disposition {
                        ProposalDisposition::Retryable => RuntimeError::NotLeader {
                            node_id: self.replica.node_id.clone(),
                            term: self.replica.current_term,
                            leader_hint: self.replica.leader_id.clone(),
                        },
                        other => RuntimeError::Apply(format!("proposal rejected: {other:?}")),
                    };
                    let _ = pending.reply.send(Err(err));
                }
            }
            ReplicaEffect::ReadOutcome { .. }
            | ReplicaEffect::LifecycleChanged { .. }
            | ReplicaEffect::PersistHardState { .. }
            | ReplicaEffect::PersistRebuildMarker { .. }
            | ReplicaEffect::PersistEntries { .. }
            | ReplicaEffect::FlushLog { .. }
            | ReplicaEffect::PersistCommit { .. }
            | ReplicaEffect::PersistSnapshot { .. } => {}
        }
    }

    fn apply_committed_entries(&mut self, entries: &[ReplicatedEntry]) -> Result<(), RuntimeError> {
        for entry in entries {
            if let Some(err) = self.halted_error() {
                return Err(err);
            }
            if entry.is_leader_noop() {
                if let Ok(token) = compute_fencing_token(entry.term, entry.index)
                    && let Ok(entry_ref) = self.identity.entry_ref(entry)
                {
                    if token > self.highest_fencing_token {
                        self.highest_fencing_token = token;
                    }
                    self.term_fence = Some(TermFence {
                        term: entry.term,
                        term_start_index: entry.index,
                        token,
                        commit_receipt_ref: entry_ref,
                    });
                }
                let prev_applied = self.verified_last_applied;
                self.verified_last_applied = entry.index;
                self.replica.last_applied = entry.index;
                let hard = self.hard_state_snapshot(
                    self.replica.current_term,
                    self.replica.voted_for.clone(),
                    matches!(self.replica.rejoin, ReplicaRejoin::Recovering(_)),
                );
                if let Err(err) = self.store.save_hard_state(&hard) {
                    self.verified_last_applied = prev_applied;
                    self.replica.last_applied = prev_applied;
                    self.halt_on_storage_error(&err);
                    return Err(err);
                }
                continue;
            }
            let (fence, commit_receipt_ref) = match self.term_fence.as_ref().filter(|f| f.term == entry.term) {
                Some(active) => (active.token, active.commit_receipt_ref.clone()),
                None => match compute_fencing_token(entry.term, entry.index) {
                    Ok(token) => {
                        if token > self.highest_fencing_token {
                            self.highest_fencing_token = token;
                        }
                        let entry_ref = self.identity.entry_ref(entry).unwrap_or_default();
                        (token, entry_ref)
                    }
                    Err(err) => {
                        let halted_err = self.halt_on_apply_error(err.to_string());
                        if let Some(pending) = self.pending_proposals.remove(&entry.request_ref) {
                            let _ = pending.reply.send(Err(halted_err.clone()));
                        }
                        return Err(halted_err);
                    }
                },
            };
            let Some(payload) = self.payloads.get(&entry.command_ref).cloned() else {
                let msg =
                    format!("missing command payload for committed entry {} ({})", entry.index, entry.command_ref);
                let err = self.halt_on_apply_error(msg);
                if let Some(pending) = self.pending_proposals.remove(&entry.request_ref) {
                    let _ = pending.reply.send(Err(err.clone()));
                }
                return Err(err);
            };
            match self.state_machine.apply(entry.index, entry.term, fence, &payload) {
                Ok(response) => {
                    let prev_applied = self.verified_last_applied;
                    let prev_commits = self.applied_commits;
                    self.applied_commits = self.applied_commits.saturating_add(1);
                    self.verified_last_applied = entry.index;
                    self.replica.last_applied = entry.index;
                    let hard = self.hard_state_snapshot(
                        self.replica.current_term,
                        self.replica.voted_for.clone(),
                        matches!(self.replica.rejoin, ReplicaRejoin::Recovering(_)),
                    );
                    if let Err(err) = self.store.save_hard_state(&hard) {
                        self.applied_commits = prev_commits;
                        self.verified_last_applied = prev_applied;
                        self.replica.last_applied = prev_applied;
                        self.halt_on_storage_error(&err);
                        if let Some(pending) = self.pending_proposals.remove(&entry.request_ref) {
                            let _ = pending.reply.send(Err(err.clone()));
                        }
                        return Err(err);
                    }
                    if let Some(pending) = self.pending_proposals.remove(&entry.request_ref) {
                        let _ = pending.reply.send(Ok(CommitOutcome {
                            leader_node: self.replica.node_id.clone(),
                            term: entry.term,
                            log_index: entry.index,
                            fencing_token: fence,
                            commit_receipt_ref,
                            command_ref: entry.command_ref.clone(),
                            response,
                        }));
                    }
                }
                Err(msg) => {
                    // Fail-closed halt on apply error: do NOT increment `applied_commits`,
                    // do NOT advance `last_applied`, and do NOT persist a skipped index.
                    let err = self.halt_on_apply_error(format!("state machine apply failed at {}: {msg}", entry.index));
                    if let Some(pending) = self.pending_proposals.remove(&entry.request_ref) {
                        let _ = pending.reply.send(Err(err.clone()));
                    }
                    return Err(err);
                }
            }
        }
        Ok(())
    }

    fn maybe_create_snapshot(&mut self) {
        let genesis_due = self.needs_genesis_snapshot
            && self.replica.role == ReplicaRole::Leader
            && self.replica.quorum_confirmed_term == Some(self.replica.current_term)
            && self.replica.last_applied >= 1;
        if !genesis_due && !is_snapshot_due(&self.replica) {
            return;
        }
        match self.state_machine.create_snapshot() {
            Ok(bytes) => {
                let application_state_ref = content_ref_bytes(&bytes);
                if genesis_due {
                    let hard = self.hard_state_snapshot(
                        self.replica.current_term,
                        self.replica.voted_for.clone(),
                        matches!(self.replica.rejoin, ReplicaRejoin::Recovering(_)),
                    );
                    if let Err(err) = self.store.save_genesis_seed_parts(
                        self.replica.last_applied,
                        self.replica.current_term,
                        &application_state_ref,
                        &bytes,
                        &hard,
                    ) {
                        self.halt_on_storage_error(&err);
                        return;
                    }
                    self.has_genesis_seed = true;
                }
                self.pending_snapshot_bytes = Some(bytes);
                self.needs_genesis_snapshot = false;
                self.step(ReplicaEvent::CreateSnapshot { application_state_ref });
                self.pending_snapshot_bytes = None;
            }
            Err(err) => {
                self.last_error = Some(format!("create snapshot failed: {err}"));
            }
        }
    }

    fn send_envelope(&self, envelope: ReplicaMessageEnvelope) {
        let mut command_payloads = BTreeMap::new();
        if let Message::AppendEntries { ref entries, .. } = envelope.message {
            for entry in entries {
                if !entry.is_leader_noop()
                    && let Some(bytes) = self.payloads.get(&entry.command_ref)
                {
                    command_payloads.insert(entry.command_ref.clone(), bytes.clone());
                }
            }
        }
        let snapshot_bytes = if matches!(envelope.message, Message::InstallSnapshot { .. }) {
            self.pending_snapshot_bytes.clone().or_else(|| self.store.load_snapshot_bytes().ok().flatten())
        } else {
            None
        };
        let genesis_seed = if matches!(self.config.bootstrap_mode, BootstrapMode::GenesisSeed { .. })
            && self.seeded
            && matches!(envelope.message, Message::AppendEntries { .. })
            && !self.peers_known_seeded.contains(&envelope.to)
        {
            let persisted_seed = if self.has_genesis_seed {
                self.store.load_genesis_seed().ok().flatten()
            } else {
                None
            };
            persisted_seed.or_else(|| {
                let snap = self.replica.snapshot.as_ref()?;
                let bytes =
                    self.pending_snapshot_bytes.clone().or_else(|| self.store.load_snapshot_bytes().ok().flatten())?;
                Some(GenesisSeedPayload {
                    snapshot_index: snap.last_included_index,
                    snapshot_term: snap.last_included_term,
                    application_state_ref: snap.application_state_ref.clone(),
                    bytes,
                })
            })
        } else {
            None
        };
        let frame = RuntimeFrame {
            envelope,
            command_payloads,
            snapshot_bytes,
            sender_seeded: self.seeded,
            bootstrap_seed: self.is_bootstrap_seed,
            genesis_seed,
        };
        self.transport.send(&frame);
    }

    fn hard_state_snapshot(&self, term: u64, voted_for: Option<String>, recovery_required: bool) -> PersistedHardState {
        self.hard_state_snapshot_for(&self.replica, term, voted_for, recovery_required)
    }

    fn hard_state_snapshot_for(
        &self,
        replica: &ReplicaState,
        term: u64,
        voted_for: Option<String>,
        recovery_required: bool,
    ) -> PersistedHardState {
        let rebuild_cause = match &replica.rejoin {
            ReplicaRejoin::Rebuilding(rebuild) => Some(PersistedRebuildCause::from(rebuild.cause)),
            _ => None,
        };
        let active_fence = self.term_fence.as_ref().filter(|f| f.term == term);
        PersistedHardState {
            current_term: term,
            voted_for,
            commit_index: replica.commit_index,
            last_applied: self.verified_last_applied,
            highest_fencing_token: self.highest_fencing_token,
            recovery_required,
            rebuild_cause,
            seeded: self.seeded,
            is_bootstrap_seed: self.is_bootstrap_seed,
            applied_commits: self.applied_commits,
            term_start_index: active_fence.map(|f| f.term_start_index),
            term_start_entry_ref: active_fence.map(|f| f.commit_receipt_ref.clone()),
            term_fencing_token: active_fence.map(|f| f.token),
        }
    }

    fn leader_ready(&self) -> bool {
        self.replica.role == ReplicaRole::Leader
            && self.seeded
            && !self.needs_genesis_snapshot
            && !is_cut_off_leader(&self.replica)
            && self.replica.quorum_confirmed_term == Some(self.replica.current_term)
            && self.term_fence.as_ref().is_some_and(|f| f.term == self.replica.current_term)
    }

    fn reseed_election_timeout(&mut self) {
        let salt = self
            .replica
            .election_timer_sequence
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(cmd_tx_seed(self.local_addr));
        let deprioritized = self.config.preferred_leader.as_deref().is_some_and(|pref| pref != self.replica.node_id);
        self.election_timeout_ticks =
            deterministic_election_ticks(&self.replica.membership.voters, salt, deprioritized);
    }

    fn fail_pending_leadership_lost(&mut self) {
        let drained = std::mem::take(&mut self.pending_proposals);
        for (_, pending) in drained {
            let _ = pending.reply.send(Err(RuntimeError::LeadershipLost {
                term: pending.term,
                log_index: pending.log_index,
            }));
        }
    }

    fn fail_all_pending(&mut self, err: RuntimeError) {
        let drained = std::mem::take(&mut self.pending_proposals);
        for (_, pending) in drained {
            let _ = pending.reply.send(Err(err.clone()));
        }
    }

    fn publish_telemetry(&self) {
        let next = build_telemetry(&TelemetryInput {
            replica: &self.replica,
            local_addr: self.local_addr,
            preferred_leader: self.config.preferred_leader.as_deref(),
            tick_ms: self.tick_ms,
            seeded: self.seeded,
            needs_genesis_snapshot: self.needs_genesis_snapshot,
            term_fence: self.term_fence.as_ref(),
            highest_fencing_token: self.highest_fencing_token,
            applied_commits: self.applied_commits,
            snapshots_installed: self.snapshots_installed,
            transfers_sent: self.transfers_sent,
            transfers_accepted: self.transfers_accepted,
            counters: &self.counters,
            isolated: &self.isolated,
            last_error: self.last_error.clone(),
        });
        if let Ok(mut guard) = self.telemetry.snapshot.lock() {
            *guard = next;
        }
    }
}

fn partition_effects(effects: Vec<ReplicaEffect>) -> (Vec<ReplicaEffect>, Vec<ReplicaEffect>) {
    // Crash-safe durability order:
    // 1. Log entries & flushes (`PersistEntries`, `FlushLog`) so log indexes exist on disk before any
    //    commit_index or hard state referencing them is persisted.
    // 2. Snapshots (`PersistSnapshot`) so compacted prefixes are durable before metadata commits.
    // 3. Hard state & commit markers (`PersistRebuildMarker`, `PersistHardState`, `PersistCommit`).
    let mut entries_and_flush = Vec::new();
    let mut snapshots = Vec::new();
    let mut hard_state_and_commit = Vec::new();
    let mut post_persist = Vec::with_capacity(effects.len());
    for effect in effects {
        match effect {
            ReplicaEffect::PersistEntries { .. } | ReplicaEffect::FlushLog { .. } => entries_and_flush.push(effect),
            ReplicaEffect::PersistSnapshot { .. } => snapshots.push(effect),
            ReplicaEffect::PersistRebuildMarker { .. }
            | ReplicaEffect::PersistHardState { .. }
            | ReplicaEffect::PersistCommit { .. } => hard_state_and_commit.push(effect),
            other => post_persist.push(other),
        }
    }
    let mut persistence = Vec::with_capacity(entries_and_flush.len() + snapshots.len() + hard_state_and_commit.len());
    persistence.extend(entries_and_flush);
    persistence.extend(snapshots);
    persistence.extend(hard_state_and_commit);
    (persistence, post_persist)
}

struct TelemetryInput<'a> {
    replica: &'a ReplicaState,
    local_addr: SocketAddr,
    preferred_leader: Option<&'a str>,
    tick_ms: u64,
    seeded: bool,
    needs_genesis_snapshot: bool,
    term_fence: Option<&'a TermFence>,
    highest_fencing_token: u64,
    applied_commits: u64,
    snapshots_installed: u64,
    transfers_sent: u64,
    transfers_accepted: u64,
    counters: &'a TransportCounters,
    isolated: &'a AtomicBool,
    last_error: Option<String>,
}

fn build_telemetry(input: &TelemetryInput<'_>) -> RaftTelemetry {
    let replica = input.replica;
    let local_addr = input.local_addr;
    let preferred_leader = input.preferred_leader;
    let tick_ms = input.tick_ms;
    let seeded = input.seeded;
    let needs_genesis_snapshot = input.needs_genesis_snapshot;
    let term_fence = input.term_fence;
    let highest_fencing_token = input.highest_fencing_token;
    let applied_commits = input.applied_commits;
    let snapshots_installed = input.snapshots_installed;
    let transfers_sent = input.transfers_sent;
    let transfers_accepted = input.transfers_accepted;
    let counters = input.counters;
    let isolated = input.isolated;
    let last_error = input.last_error.clone();
    let role = match replica.role {
        ReplicaRole::Leader => "leader",
        ReplicaRole::Follower => "follower",
        ReplicaRole::Candidate => "candidate",
    };
    let lifecycle = match replica.lifecycle {
        ReplicaLifecycle::Running => "running",
        ReplicaLifecycle::Draining => "draining",
        ReplicaLifecycle::Stopped => "stopped",
    };
    let last_log_index = replica
        .log
        .last()
        .map(|entry| entry.index)
        .or_else(|| replica.snapshot.as_ref().map(|s| s.last_included_index))
        .unwrap_or(0);
    let has_quorum = match replica.role {
        ReplicaRole::Leader => !is_cut_off_leader(replica),
        ReplicaRole::Follower => replica.leader_id.is_some() && replica.is_leader_contact_fresh,
        ReplicaRole::Candidate => false,
    };
    let active_fence = term_fence.filter(|f| f.term == replica.current_term);
    let leader_ready = replica.role == ReplicaRole::Leader
        && seeded
        && !needs_genesis_snapshot
        && has_quorum
        && replica.quorum_confirmed_term == Some(replica.current_term)
        && active_fence.is_some();

    RaftTelemetry {
        node_id: replica.node_id.clone(),
        listen: local_addr.to_string(),
        voters: replica.membership.voters.clone(),
        peer_count: replica.membership.voters.len().saturating_sub(1),
        quorum_size: (replica.membership.voters.len() / 2).saturating_add(1),
        role: role.to_owned(),
        lifecycle: lifecycle.to_owned(),
        term: replica.current_term,
        leader_id: replica.leader_id.clone(),
        preferred_leader: preferred_leader.map(str::to_owned),
        tick_ms,
        commit_index: replica.commit_index,
        last_log_index,
        has_quorum,
        leader_ready,
        seeded,
        fencing_token: active_fence.map(|f| f.token),
        term_start_index: active_fence.map(|f| f.term_start_index),
        term_start_entry_ref: active_fence.map(|f| f.commit_receipt_ref.clone()),
        highest_fencing_token,
        applied_commits,
        snapshots_installed,
        pre_vote_active: replica.pre_vote.is_some(),
        rebuilding: matches!(replica.rejoin, ReplicaRejoin::Rebuilding(_)),
        isolated: isolated.load(Ordering::Acquire),
        peer_frames_received: counters.frames_received.load(Ordering::Relaxed),
        peer_frames_rejected: counters.frames_rejected.load(Ordering::Relaxed),
        peer_frames_dropped: counters.frames_dropped.load(Ordering::Relaxed),
        frames_unauthenticated: counters.frames_unauthenticated.load(Ordering::Relaxed),
        leadership_transfers_sent: transfers_sent,
        leadership_transfers_accepted: transfers_accepted,
        last_error,
    }
}

/// Populate `term_fence` and advance `highest_fencing_token` monotonically when restoring an
/// application snapshot whose covered log prefix compacts the leader's term-start no-op entry.
fn restore_snapshot_fence(
    identity: &MoltenRaftIdentity,
    snapshot: &ReplicaSnapshot,
    current_term: u64,
    term_fence: &mut Option<TermFence>,
    highest_fencing_token: &mut u64,
) {
    if let Some(existing) = term_fence.as_ref()
        && existing.term == snapshot.last_included_term
    {
        if existing.token > *highest_fencing_token {
            *highest_fencing_token = existing.token;
        }
        return;
    }

    // Index 1 is always the first elected leader's term-start no-op entry, and term 1 can only
    // start at index 1 because term 0 never appends log entries.
    let is_exact_term_start_at_one = snapshot.last_included_index == 1 || snapshot.last_included_term == 1;
    let term_start_index = if is_exact_term_start_at_one {
        1
    } else {
        snapshot.last_included_index
    };
    let Ok(token) = compute_fencing_token(snapshot.last_included_term, term_start_index) else {
        return;
    };
    if token > *highest_fencing_token {
        *highest_fencing_token = token;
    }
    if snapshot.last_included_term == current_term
        && term_fence.as_ref().is_none_or(|existing| existing.term < snapshot.last_included_term)
    {
        let commit_receipt_ref = if is_exact_term_start_at_one {
            let noop = ReplicatedEntry::leader_noop(1, snapshot.last_included_term);
            identity.entry_ref(&noop).unwrap_or_else(|_| snapshot.snapshot_ref.clone())
        } else {
            snapshot.snapshot_ref.clone()
        };
        *term_fence = Some(TermFence {
            term: snapshot.last_included_term,
            term_start_index,
            token,
            commit_receipt_ref,
        });
    }
}

#[cfg(test)]
mod unit_tests {
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    use molten_raft_core::identity::ReplicaIdentity as _;
    use molten_raft_core::model::ReplicaSnapshot;
    use molten_raft_core::model::ReplicatedEntry;

    use super::TermFence;
    use super::compute_fencing_token;
    use super::restore_snapshot_fence;
    use crate::identity::MoltenRaftIdentity;
    use crate::identity::labeled_ref;
    use crate::store::PersistedHardState;

    fn snapshot_at(index: u64, term: u64) -> ReplicaSnapshot {
        ReplicaSnapshot {
            snapshot_ref: labeled_ref("snapshot", &format!("{term}:{index}")),
            group_binding_ref: labeled_ref("group", "test"),
            membership_ref: labeled_ref("membership", "test"),
            config_epoch: 1,
            fencing_epoch: 1,
            last_included_index: index,
            last_included_term: term,
            application_state_ref: labeled_ref("app", &format!("{term}:{index}")),
            completed_requests: BTreeMap::new(),
        }
    }

    #[test]
    fn restore_snapshot_fence_populates_exact_noop_fence_for_genesis_snapshot() -> Result<(), String> {
        let identity = MoltenRaftIdentity;
        let snap = snapshot_at(1, 3);
        let mut term_fence = None;
        let mut highest = 0;

        restore_snapshot_fence(&identity, &snap, 3, &mut term_fence, &mut highest);

        let expected_token = compute_fencing_token(3, 1).map_err(|err| err.to_string())?;
        let expected_ref = identity.entry_ref(&ReplicatedEntry::leader_noop(1, 3)).map_err(|err| format!("{err:?}"))?;
        assert_eq!(highest, expected_token);
        assert_eq!(
            term_fence,
            Some(TermFence {
                term: 3,
                term_start_index: 1,
                token: expected_token,
                commit_receipt_ref: expected_ref,
            })
        );
        Ok(())
    }

    #[test]
    fn restore_snapshot_fence_resolves_term_one_snapshot_past_index_one() -> Result<(), String> {
        let identity = MoltenRaftIdentity;
        let snap = snapshot_at(7, 1);
        let mut term_fence = None;
        let mut highest = 0;

        restore_snapshot_fence(&identity, &snap, 1, &mut term_fence, &mut highest);

        let expected_token = compute_fencing_token(1, 1).map_err(|err| err.to_string())?;
        let expected_ref = identity.entry_ref(&ReplicatedEntry::leader_noop(1, 1)).map_err(|err| format!("{err:?}"))?;
        assert_eq!(highest, expected_token);
        assert_eq!(
            term_fence,
            Some(TermFence {
                term: 1,
                term_start_index: 1,
                token: expected_token,
                commit_receipt_ref: expected_ref,
            })
        );
        Ok(())
    }

    #[test]
    fn restore_snapshot_fence_preserves_existing_same_term_fence_without_inflating_highest() -> Result<(), String> {
        let identity = MoltenRaftIdentity;
        let existing_token = compute_fencing_token(2, 6).map_err(|err| err.to_string())?;
        let existing_ref = identity.entry_ref(&ReplicatedEntry::leader_noop(6, 2)).map_err(|err| format!("{err:?}"))?;
        let existing = TermFence {
            term: 2,
            term_start_index: 6,
            token: existing_token,
            commit_receipt_ref: existing_ref,
        };
        let mut term_fence = Some(existing.clone());
        let mut highest = existing_token;

        restore_snapshot_fence(&identity, &snapshot_at(12, 2), 2, &mut term_fence, &mut highest);

        assert_eq!(term_fence, Some(existing));
        assert_eq!(highest, existing_token);
        Ok(())
    }

    #[test]
    fn restore_snapshot_fence_older_term_raises_highest_without_setting_stale_current_fence() -> Result<(), String> {
        let identity = MoltenRaftIdentity;
        let mut term_fence = None;
        let mut highest = 0;

        restore_snapshot_fence(&identity, &snapshot_at(5, 1), 2, &mut term_fence, &mut highest);

        let expected_token = compute_fencing_token(1, 1).map_err(|err| err.to_string())?;
        assert_eq!(highest, expected_token);
        assert!(term_fence.is_none());
        Ok(())
    }

    #[test]
    fn restore_snapshot_fence_is_monotonic_for_non_genesis_higher_term_snapshot() -> Result<(), String> {
        let identity = MoltenRaftIdentity;
        let snap = snapshot_at(10, 2);
        let mut term_fence = None;
        let mut highest = compute_fencing_token(3, 1).map_err(|err| err.to_string())?;

        restore_snapshot_fence(&identity, &snap, 2, &mut term_fence, &mut highest);

        let snap_token = compute_fencing_token(2, 10).map_err(|err| err.to_string())?;
        assert_eq!(highest, compute_fencing_token(3, 1).map_err(|err| err.to_string())?);
        assert_eq!(
            term_fence,
            Some(TermFence {
                term: 2,
                term_start_index: 10,
                token: snap_token,
                commit_receipt_ref: snap.snapshot_ref,
            })
        );
        Ok(())
    }

    struct FaultStore {
        fail_hard_state: std::sync::atomic::AtomicBool,
        fail_persist_entries: std::sync::atomic::AtomicBool,
        saved_hard_states: Mutex<Vec<PersistedHardState>>,
        op_log: Mutex<Vec<&'static str>>,
    }

    impl FaultStore {
        fn new(fail_hard_state: bool) -> Self {
            Self {
                fail_hard_state: std::sync::atomic::AtomicBool::new(fail_hard_state),
                fail_persist_entries: std::sync::atomic::AtomicBool::new(false),
                saved_hard_states: Mutex::new(Vec::new()),
                op_log: Mutex::new(Vec::new()),
            }
        }

        fn failing_entries() -> Self {
            Self {
                fail_hard_state: std::sync::atomic::AtomicBool::new(false),
                fail_persist_entries: std::sync::atomic::AtomicBool::new(true),
                saved_hard_states: Mutex::new(Vec::new()),
                op_log: Mutex::new(Vec::new()),
            }
        }
    }

    impl super::RaftStorageBackend for FaultStore {
        fn save_hard_state(&self, hard_state: &PersistedHardState) -> Result<(), super::RuntimeError> {
            if let Ok(mut guard) = self.op_log.lock() {
                guard.push("save_hard_state");
            }
            if self.fail_hard_state.load(std::sync::atomic::Ordering::Acquire) {
                return Err(super::RuntimeError::Storage("injected disk failure on save_hard_state".to_owned()));
            }
            if let Ok(mut guard) = self.saved_hard_states.lock() {
                guard.push(hard_state.clone());
            }
            Ok(())
        }

        fn persist_step_atomic(&self, batch: &super::RaftStepBatch<'_>) -> Result<(), super::RuntimeError> {
            if batch.truncate_from.is_some() || !batch.entries.is_empty() {
                if let Ok(mut guard) = self.op_log.lock() {
                    guard.push("persist_entries");
                }
                if self.fail_persist_entries.load(std::sync::atomic::Ordering::Acquire) {
                    return Err(super::RuntimeError::Storage("injected disk failure on persist_entries".to_owned()));
                }
            }
            if batch.snapshot.is_some()
                && let Ok(mut guard) = self.op_log.lock()
            {
                guard.push("persist_snapshot");
            }
            if let Some(hard_state) = batch.hard_state {
                self.save_hard_state(hard_state)?;
            }
            Ok(())
        }

        fn load_snapshot_bytes(&self) -> Result<Option<Vec<u8>>, super::RuntimeError> {
            Ok(None)
        }

        fn load_genesis_seed(&self) -> Result<Option<crate::wire::GenesisSeedPayload>, super::RuntimeError> {
            Ok(None)
        }

        fn save_genesis_seed(
            &self,
            _seed: &crate::wire::GenesisSeedPayload,
            _hard_state: &PersistedHardState,
        ) -> Result<(), super::RuntimeError> {
            Ok(())
        }

        fn save_genesis_seed_parts(
            &self,
            _snapshot_index: u64,
            _snapshot_term: u64,
            _application_state_ref: &str,
            _bytes: &[u8],
            _hard_state: &PersistedHardState,
        ) -> Result<(), super::RuntimeError> {
            Ok(())
        }
    }

    struct RecordingTransport {
        sent: Mutex<Vec<crate::wire::RuntimeFrame>>,
    }

    impl RecordingTransport {
        fn new() -> Self {
            Self {
                sent: Mutex::new(Vec::new()),
            }
        }

        fn sent_count(&self) -> usize {
            self.sent.lock().map(|g| g.len()).unwrap_or(0)
        }
    }

    impl super::RaftTransportBackend for RecordingTransport {
        fn send(&self, frame: &crate::wire::RuntimeFrame) {
            if let Ok(mut guard) = self.sent.lock() {
                guard.push(frame.clone());
            }
        }
    }

    struct FaultStateMachine {
        fail_at_index: Option<u64>,
        applied_indices: Mutex<Vec<u64>>,
    }

    impl FaultStateMachine {
        fn new(fail_at_index: Option<u64>) -> Self {
            Self {
                fail_at_index,
                applied_indices: Mutex::new(Vec::new()),
            }
        }
    }

    impl super::RaftStateMachine for FaultStateMachine {
        fn apply(&self, log_index: u64, _term: u64, _fencing_token: u64, payload: &[u8]) -> Result<Vec<u8>, String> {
            if self.fail_at_index == Some(log_index) {
                return Err(format!("injected apply failure at index {log_index}"));
            }
            if let Ok(mut guard) = self.applied_indices.lock() {
                guard.push(log_index);
            }
            Ok(payload.to_vec())
        }

        fn create_snapshot(&self) -> Result<Vec<u8>, String> {
            Ok(Vec::new())
        }

        fn install_snapshot(
            &self,
            _last_included_index: u64,
            _last_included_term: u64,
            _bytes: &[u8],
        ) -> Result<(), String> {
            Ok(())
        }
    }

    fn test_driver(
        store: FaultStore,
        transport: RecordingTransport,
        state_machine: std::sync::Arc<dyn super::RaftStateMachine>,
    ) -> Result<super::RuntimeDriver<FaultStore, RecordingTransport>, String> {
        let local_addr = std::net::SocketAddr::from(([127, 0, 0, 1], 19999));
        let mut peers = BTreeMap::new();
        peers.insert("node-b".to_owned(), std::net::SocketAddr::from(([127, 0, 0, 1], 20001)));
        peers.insert("node-c".to_owned(), std::net::SocketAddr::from(([127, 0, 0, 1], 20002)));
        let config = super::RaftNodeConfig {
            group_name: "test-safety".to_owned(),
            command_schema: "test.cmd.v1".to_owned(),
            node_id: "node-a".to_owned(),
            listen_addr: local_addr,
            peers,
            key: crate::wire::ClusterKey::from_secret(&[7u8; 32]).map_err(|err| format!("cluster key: {err}"))?,
            state_dir: None,
            tick: std::time::Duration::from_millis(50),
            commit_timeout: std::time::Duration::from_secs(2),
            snapshot_threshold: 100,
            preferred_leader: None,
            bootstrap_mode: super::BootstrapMode::Immediate,
            rebuild_on_empty: false,
            relay_policy: super::MeshRelayPolicy::Disabled,
        };
        let identity = MoltenRaftIdentity;
        let group_binding_ref = labeled_ref("group", &config.group_name);
        let membership_ref = labeled_ref("membership", &config.group_name);
        let profile = molten_raft_core::model::ReplicaProfile {
            profile_ref: labeled_ref("profile", &config.group_name),
            group_binding_ref: group_binding_ref.clone(),
            service_generation: super::SERVICE_GENERATION,
            protocol_ref: labeled_ref("protocol", "raft-v1"),
            durable_log_ref: labeled_ref("log", &config.group_name),
            snapshot_store_ref: labeled_ref("snapshot-store", &config.group_name),
            timer_profile_ref: labeled_ref("timer", &config.group_name),
            entropy_profile_ref: labeled_ref("entropy", &config.group_name),
            placement_ref: labeled_ref("placement", &config.group_name),
            fencing_ref: labeled_ref("fencing", &config.group_name),
            fencing_epoch: super::FENCING_EPOCH,
            supervision_ref: labeled_ref("supervision", &config.group_name),
            resource_profile_ref: labeled_ref("resource", &config.group_name),
            heartbeat_ticks: super::HEARTBEAT_TICKS,
            election_min_ticks: super::ELECTION_MIN_TICKS,
            election_max_ticks: super::ELECTION_MAX_TICKS,
            max_log_entries: molten_raft_core::model::MAX_REPLICA_LOG_ENTRIES,
            snapshot_threshold_entries: config.snapshot_threshold,
            request_retention_entries: super::REQUEST_RETENTION,
            max_message_entries: molten_raft_core::model::MAX_REPLICA_MESSAGE_ENTRIES,
            max_effects_per_step: super::EFFECT_LIMIT,
        };
        let membership = molten_raft_core::model::StaticMembership {
            membership_ref,
            config_epoch: super::CONFIG_EPOCH,
            voters: vec!["node-a".to_owned(), "node-b".to_owned(), "node-c".to_owned()],
        };
        let replica = molten_raft_core::admission::initial_state("node-a".to_owned(), membership, profile, &identity)
            .map_err(|err| format!("initial replica: {err}"))?;
        let counters = std::sync::Arc::new(crate::transport::TransportCounters::default());
        let isolated = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let shutdown = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let initial_telemetry = super::build_telemetry(&super::TelemetryInput {
            replica: &replica,
            local_addr,
            preferred_leader: None,
            tick_ms: 50,
            seeded: true,
            needs_genesis_snapshot: false,
            term_fence: None,
            highest_fencing_token: 0,
            applied_commits: 0,
            snapshots_installed: 0,
            transfers_sent: 0,
            transfers_accepted: 0,
            counters: &counters,
            isolated: &isolated,
            last_error: None,
        });
        Ok(super::RuntimeDriver {
            config,
            local_addr,
            tick_ms: 50,
            command_schema_ref: labeled_ref("schema", "test.cmd.v1"),
            identity,
            replica,
            store,
            transport,
            counters,
            state_machine,
            payloads: BTreeMap::new(),
            pending_snapshot_bytes: None,
            has_genesis_seed: false,
            seeded: true,
            is_bootstrap_seed: false,
            needs_genesis_snapshot: false,
            peers_known_seeded: std::collections::BTreeSet::new(),
            term_fence: None,
            highest_fencing_token: 0,
            applied_commits: 0,
            verified_last_applied: 0,
            storage_halted: None,
            apply_halted: None,
            snapshots_installed: 0,
            transfers_sent: 0,
            transfers_accepted: 0,
            last_error: None,
            ticks_since_reset: 0,
            election_timeout_ticks: 6,
            heartbeat_ticks_elapsed: 0,
            non_preferred_leader_ticks: 0,
            transfer_cooldown_ticks: 0,
            pending_proposals: BTreeMap::new(),
            telemetry: std::sync::Arc::new(super::SharedTelemetry {
                snapshot: Mutex::new(initial_telemetry),
            }),
            isolated,
            shutdown,
        })
    }

    #[test]
    fn persist_hard_state_failure_emits_zero_send_envelopes_and_halts_replica() -> Result<(), String> {
        let store = FaultStore::new(true);
        let transport = RecordingTransport::new();
        let sm = std::sync::Arc::new(FaultStateMachine::new(None));
        let mut driver = test_driver(store, transport, sm)?;

        // RequestVote for term 1 triggers PersistHardState + Send(VoteResponse { granted: true }).
        // Because save_hard_state fails, ZERO Send envelopes may be emitted and replica state must
        // stay at term 0 / voted_for = None with storage_halted fenced!
        let vote_req = molten_raft_core::model::ReplicaMessageEnvelope {
            group_binding_ref: driver.replica.profile.group_binding_ref.clone(),
            service_generation: super::SERVICE_GENERATION,
            from: "node-b".to_owned(),
            to: "node-a".to_owned(),
            message: molten_raft_core::model::Message::RequestVote {
                term: 1,
                candidate_id: "node-b".to_owned(),
                last_log_index: 0,
                last_log_term: 0,
                config_epoch: super::CONFIG_EPOCH,
                fencing_epoch: super::FENCING_EPOCH,
            },
        };
        driver.step(molten_raft_core::model::ReplicaEvent::Message { envelope: vote_req });

        assert_eq!(
            driver.transport.sent_count(),
            0,
            "Raft §5.2 violation: must NEVER send VoteResponse when PersistHardState fails"
        );
        assert_eq!(driver.replica.current_term, 0, "replica term must not advance on failed persistence");
        assert!(driver.replica.voted_for.is_none(), "replica voted_for must not advance on failed persistence");
        assert!(driver.storage_halted.is_some(), "driver must enter storage_halted fenced state");

        // Even if storage later recovers, halted driver refuses further transitions until restart.
        driver.store.fail_hard_state.store(false, std::sync::atomic::Ordering::Release);
        driver.on_tick();
        assert_eq!(driver.transport.sent_count(), 0);
        Ok(())
    }

    #[test]
    fn state_machine_apply_error_and_missing_payload_halt_without_advancing_last_applied() -> Result<(), String> {
        // Case A: state_machine.apply fails on index 2 after index 1 succeeds.
        let store = FaultStore::new(false);
        let transport = RecordingTransport::new();
        let sm = std::sync::Arc::new(FaultStateMachine::new(Some(2)));
        let mut driver = test_driver(store, transport, sm.clone())?;

        let payload1 = b"cmd-one".to_vec();
        let payload2 = b"cmd-two".to_vec();
        let cmd1_ref = crate::identity::content_ref_bytes(&payload1);
        let cmd2_ref = crate::identity::content_ref_bytes(&payload2);
        driver.payloads.insert(cmd1_ref.clone(), payload1);
        driver.payloads.insert(cmd2_ref.clone(), payload2);

        let entries = vec![
            ReplicatedEntry {
                index: 1,
                term: 1,
                request_ref: labeled_ref("req", "1"),
                command_ref: cmd1_ref,
                command_schema_ref: labeled_ref("schema", "test.cmd.v1"),
            },
            ReplicatedEntry {
                index: 2,
                term: 1,
                request_ref: labeled_ref("req", "2"),
                command_ref: cmd2_ref,
                command_schema_ref: labeled_ref("schema", "test.cmd.v1"),
            },
        ];

        let res = driver.apply_committed_entries(&entries);
        assert!(res.is_err(), "apply error at index 2 must fail closed");
        assert!(driver.apply_halted.is_some(), "driver must set apply_halted");
        assert_eq!(driver.applied_commits, 1, "only index 1 succeeded; index 2 must not increment applied_commits");
        assert_eq!(driver.verified_last_applied, 1, "verified_last_applied must stop at 1");
        assert_eq!(driver.replica.last_applied, 1, "replica.last_applied must NOT advance past failing entry 2");
        let last_persisted = driver
            .store
            .saved_hard_states
            .lock()
            .map_err(|_| "lock poisoned".to_owned())?
            .last()
            .cloned()
            .ok_or_else(|| "hard state persisted for entry 1".to_owned())?;
        assert_eq!(last_persisted.last_applied, 1, "persisted hard_state.last_applied must remain 1");

        // Case B: missing payload for committed entry halts immediately without advancing last_applied.
        let store_b = FaultStore::new(false);
        let transport_b = RecordingTransport::new();
        let sm_b = std::sync::Arc::new(FaultStateMachine::new(None));
        let mut driver_b = test_driver(store_b, transport_b, sm_b)?;
        let missing_entry = ReplicatedEntry {
            index: 1,
            term: 1,
            request_ref: labeled_ref("req", "missing"),
            command_ref: labeled_ref("cmd", "not-in-payloads"),
            command_schema_ref: labeled_ref("schema", "test.cmd.v1"),
        };
        let res_b = driver_b.apply_committed_entries(&[missing_entry]);
        assert!(res_b.is_err(), "missing payload must halt apply");
        assert!(driver_b.apply_halted.is_some());
        assert_eq!(driver_b.applied_commits, 0);
        assert_eq!(driver_b.replica.last_applied, 0);
        assert_eq!(driver_b.verified_last_applied, 0);
        Ok(())
    }

    #[test]
    fn higher_term_append_entries_persists_entries_before_hard_state_and_halts_on_entry_failure() -> Result<(), String>
    {
        let payload = b"cmd-ordered".to_vec();
        let cmd_ref = crate::identity::content_ref_bytes(&payload);
        let entry = ReplicatedEntry {
            index: 1,
            term: 1,
            request_ref: labeled_ref("req", "ordered-1"),
            command_ref: cmd_ref.clone(),
            command_schema_ref: labeled_ref("schema", "test.cmd.v1"),
        };

        // Case A: Higher-term AppendEntries with entries + leader_commit must execute
        // `persist_entries` strictly BEFORE `save_hard_state` (crash-safe durability order).
        let store_ok = FaultStore::new(false);
        let transport_ok = RecordingTransport::new();
        let sm_ok = std::sync::Arc::new(FaultStateMachine::new(None));
        let mut driver_ok = test_driver(store_ok, transport_ok, sm_ok)?;
        driver_ok.payloads.insert(cmd_ref.clone(), payload.clone());
        let append_ok = molten_raft_core::model::ReplicaMessageEnvelope {
            group_binding_ref: driver_ok.replica.profile.group_binding_ref.clone(),
            service_generation: super::SERVICE_GENERATION,
            from: "node-b".to_owned(),
            to: "node-a".to_owned(),
            message: molten_raft_core::model::Message::AppendEntries {
                term: 1,
                leader_id: "node-b".to_owned(),
                prev_log_index: 0,
                prev_log_term: 0,
                entries: vec![entry.clone()],
                leader_commit: 1,
                config_epoch: super::CONFIG_EPOCH,
                fencing_epoch: super::FENCING_EPOCH,
            },
        };
        driver_ok.step(molten_raft_core::model::ReplicaEvent::Message { envelope: append_ok });
        assert!(driver_ok.storage_halted.is_none(), "healthy persist must not halt");
        let ops = driver_ok.store.op_log.lock().map_err(|_| "op_log lock poisoned".to_owned())?.clone();
        let entries_pos = ops
            .iter()
            .position(|op| *op == "persist_entries")
            .ok_or_else(|| "expected persist_entries to be called".to_owned())?;
        let hard_pos = ops
            .iter()
            .position(|op| *op == "save_hard_state")
            .ok_or_else(|| "expected save_hard_state to be called".to_owned())?;
        assert!(
            entries_pos < hard_pos,
            "persist_entries must execute BEFORE save_hard_state (observed op order: {ops:?})"
        );

        // Case B: Failure in `persist_entries` must abort BEFORE `save_hard_state`, emit ZERO
        // Send envelopes, leave replica uncommitted, and latch `storage_halted`.
        let store_fail = FaultStore::failing_entries();
        let transport_fail = RecordingTransport::new();
        let sm_fail = std::sync::Arc::new(FaultStateMachine::new(None));
        let mut driver_fail = test_driver(store_fail, transport_fail, sm_fail)?;
        driver_fail.payloads.insert(cmd_ref, payload);
        let append_fail = molten_raft_core::model::ReplicaMessageEnvelope {
            group_binding_ref: driver_fail.replica.profile.group_binding_ref.clone(),
            service_generation: super::SERVICE_GENERATION,
            from: "node-b".to_owned(),
            to: "node-a".to_owned(),
            message: molten_raft_core::model::Message::AppendEntries {
                term: 1,
                leader_id: "node-b".to_owned(),
                prev_log_index: 0,
                prev_log_term: 0,
                entries: vec![entry],
                leader_commit: 1,
                config_epoch: super::CONFIG_EPOCH,
                fencing_epoch: super::FENCING_EPOCH,
            },
        };
        driver_fail.step(molten_raft_core::model::ReplicaEvent::Message { envelope: append_fail });
        let saved = driver_fail.store.saved_hard_states.lock().map_err(|_| "saved_hard_states lock".to_owned())?;
        assert!(
            saved.is_empty(),
            "save_hard_state must NOT run when persist_entries fails (preventing commit_index > last_log_index)"
        );
        assert_eq!(driver_fail.transport.sent_count(), 0, "must emit zero Send frames on persist_entries failure");
        assert_eq!(driver_fail.replica.current_term, 0, "term must not advance on persist_entries failure");
        assert_eq!(driver_fail.replica.commit_index, 0, "commit_index must not advance on persist_entries failure");
        assert!(driver_fail.storage_halted.is_some(), "driver must latch storage_halted");
        Ok(())
    }
}
