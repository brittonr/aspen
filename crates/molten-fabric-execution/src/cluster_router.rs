//! Lease-fenced multi-node [`ClusterActorRouter`] with deterministic `B -> C -> B`
//! failover, idempotent zero-duplicate side-effect execution, and automatic
//! [`QuarantineReplayCapsule`] emission on actor trap, budget breach, or replay divergence.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fmt;

use preserves::IOValue;

/// Canonical schema identifier for emitted quarantine replay capsules.
pub const QUARANTINE_CAPSULE_SCHEMA_V1: &str = "aspen.actor-quarantine-replay-capsule.v1";
/// Canonical Preserves record label for emitted quarantine replay capsules.
pub const QUARANTINE_CAPSULE_RECORD_LABEL: &str = "actor-quarantine-replay-capsule-v1";
/// Canonical schema identifier for architecture-neutral portable Wasm actor snapshots.
pub const PORTABLE_SNAPSHOT_SCHEMA_V1: &str = "molten.wasm.portable-actor-snapshot.v1";
/// Canonical schema identifier for cross-ISA live actor migration receipts.
pub const CROSS_ISA_MIGRATION_RECEIPT_SCHEMA_V1: &str = "aspen.cross-isa-migration-receipt.v1";
/// Standard Wasm linear memory page size (64 KiB).
pub const WASM_PAGE_SIZE_BYTES: usize = 65_536;
/// Hard ceiling on linear memory pages accepted during portable cross-ISA migration.
pub const MAX_PORTABLE_MEMORY_PAGES: u32 = 256;

/// Target host ISA/OS architecture metadata attached to registered cluster nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NodeArch {
    X86_64Linux,
    Aarch64Linux,
    Aarch64Darwin,
}

impl NodeArch {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::X86_64Linux => "x86_64-linux",
            Self::Aarch64Linux => "aarch64-linux",
            Self::Aarch64Darwin => "aarch64-darwin",
        }
    }

    pub fn from_str_strict(value: &str) -> Option<Self> {
        match value {
            "x86_64-linux" => Some(Self::X86_64Linux),
            "aarch64-linux" => Some(Self::Aarch64Linux),
            "aarch64-darwin" => Some(Self::Aarch64Darwin),
            _ => None,
        }
    }
}

impl fmt::Display for NodeArch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Canonical ISA-independent Wasm scalar global value in little-endian bit representation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortableGlobalValue {
    I32(i32),
    I64(i64),
    F32Bits(u32),
    F64Bits(u64),
}

impl PortableGlobalValue {
    fn encode_le(&self, out: &mut Vec<u8>) {
        match self {
            Self::I32(v) => {
                out.push(1);
                out.extend_from_slice(&v.to_le_bytes());
            }
            Self::I64(v) => {
                out.push(2);
                out.extend_from_slice(&v.to_le_bytes());
            }
            Self::F32Bits(bits) => {
                out.push(3);
                out.extend_from_slice(&bits.to_le_bytes());
            }
            Self::F64Bits(bits) => {
                out.push(4);
                out.extend_from_slice(&bits.to_le_bytes());
            }
        }
    }
}

/// Named exported Wasm global captured in canonical sorted order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortableGlobalEntry {
    pub name: String,
    pub mutable: bool,
    pub value: PortableGlobalValue,
}

/// Architecture-neutral portable Wasm actor snapshot verified fail-closed during cross-ISA
/// live migration (`x86_64-linux <-> aarch64-linux`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortableActorSnapshotV1 {
    pub schema: String,
    pub actor_id: String,
    pub source_arch: NodeArch,
    pub module_blake3: String,
    pub linear_memory_pages: u32,
    pub linear_memory: Vec<u8>,
    pub linear_memory_blake3: String,
    pub globals_canonical: Vec<PortableGlobalEntry>,
    pub committed_seq: u64,
    pub idempotency_keys: BTreeSet<String>,
    pub snapshot_digest: String,
}

impl PortableActorSnapshotV1 {
    /// Constructs and cryptographically seals a canonical [`PortableActorSnapshotV1`].
    pub fn seal(
        actor_id: impl Into<String>,
        source_arch: NodeArch,
        module_blake3: impl Into<String>,
        linear_memory_pages: u32,
        linear_memory: Vec<u8>,
        mut globals_canonical: Vec<PortableGlobalEntry>,
        committed_seq: u64,
        idempotency_keys: BTreeSet<String>,
    ) -> Result<Self, ClusterRouterError> {
        let actor_id = actor_id.into();
        let expected_len = (linear_memory_pages as usize).checked_mul(WASM_PAGE_SIZE_BYTES).ok_or_else(|| {
            ClusterRouterError::PortableSnapshotInvalid {
                actor_id: actor_id.clone(),
                reason: "linear memory length overflow".into(),
            }
        })?;
        if linear_memory_pages == 0
            || linear_memory_pages > MAX_PORTABLE_MEMORY_PAGES
            || linear_memory.len() != expected_len
        {
            return Err(ClusterRouterError::PortableSnapshotInvalid {
                actor_id,
                reason: format!(
                    "linear memory size {} does not match {} pages",
                    linear_memory.len(),
                    linear_memory_pages
                ),
            });
        }
        globals_canonical.sort_by(|a, b| a.name.cmp(&b.name));
        let linear_memory_blake3 = blake3_ref(&linear_memory);
        let mut snap = Self {
            schema: PORTABLE_SNAPSHOT_SCHEMA_V1.to_string(),
            actor_id,
            source_arch,
            module_blake3: module_blake3.into(),
            linear_memory_pages,
            linear_memory,
            linear_memory_blake3,
            globals_canonical,
            committed_seq,
            idempotency_keys,
            snapshot_digest: String::new(),
        };
        snap.snapshot_digest = snap.compute_digest();
        snap.verify(&snap.actor_id, None, Some(source_arch))?;
        Ok(snap)
    }

    /// Computes the canonical little-endian domain-separated BLAKE3 digest matching
    /// `molten_spacewasm::wasmtime_host::PortableActorSnapshotV1::compute_digest`.
    pub fn compute_digest(&self) -> String {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"molten.wasm.portable-actor-snapshot.v1\0");
        hash_len_prefixed(&mut hasher, self.schema.as_bytes());
        hash_len_prefixed(&mut hasher, self.actor_id.as_bytes());
        hash_len_prefixed(&mut hasher, self.source_arch.as_str().as_bytes());
        hash_len_prefixed(&mut hasher, self.module_blake3.as_bytes());
        hasher.update(&self.linear_memory_pages.to_le_bytes());
        hash_len_prefixed(&mut hasher, self.linear_memory_blake3.as_bytes());
        hasher.update(&(self.globals_canonical.len() as u64).to_le_bytes());
        for global in &self.globals_canonical {
            hash_len_prefixed(&mut hasher, global.name.as_bytes());
            hasher.update(&[u8::from(global.mutable)]);
            let mut val_buf = Vec::with_capacity(9);
            global.value.encode_le(&mut val_buf);
            hasher.update(&val_buf);
        }
        hasher.update(&self.committed_seq.to_le_bytes());
        hasher.update(&(self.idempotency_keys.len() as u64).to_le_bytes());
        for key in &self.idempotency_keys {
            hash_len_prefixed(&mut hasher, key.as_bytes());
        }
        format!("blake3:{}", hasher.finalize().to_hex())
    }

    /// Verifies snapshot schema, actor identity, architecture, module parity, linear memory
    /// BLAKE3 digest, canonical global ordering, and `snapshot_digest` fail-closed.
    pub fn verify(
        &self,
        expected_actor_id: &str,
        expected_module_blake3: Option<&str>,
        expected_source_arch: Option<NodeArch>,
    ) -> Result<(), ClusterRouterError> {
        if self.schema != PORTABLE_SNAPSHOT_SCHEMA_V1 {
            return Err(ClusterRouterError::PortableSnapshotInvalid {
                actor_id: expected_actor_id.to_string(),
                reason: format!("unsupported snapshot schema '{}'", self.schema),
            });
        }
        if self.actor_id != expected_actor_id {
            return Err(ClusterRouterError::PortableSnapshotInvalid {
                actor_id: expected_actor_id.to_string(),
                reason: format!("snapshot actor_id '{}' != expected '{}'", self.actor_id, expected_actor_id),
            });
        }
        if let Some(expected_arch) = expected_source_arch
            && self.source_arch != expected_arch
        {
            return Err(ClusterRouterError::PortableSnapshotInvalid {
                actor_id: expected_actor_id.to_string(),
                reason: format!(
                    "snapshot source_arch '{}' != source node arch '{}'",
                    self.source_arch.as_str(),
                    expected_arch.as_str()
                ),
            });
        }
        if !is_valid_blake3_ref(&self.module_blake3) {
            return Err(ClusterRouterError::PortableSnapshotInvalid {
                actor_id: expected_actor_id.to_string(),
                reason: "invalid module_blake3 digest format".into(),
            });
        }
        if !is_valid_blake3_ref(&self.linear_memory_blake3) {
            return Err(ClusterRouterError::PortableSnapshotInvalid {
                actor_id: expected_actor_id.to_string(),
                reason: "invalid linear_memory_blake3 digest format".into(),
            });
        }
        if !is_valid_blake3_ref(&self.snapshot_digest) {
            return Err(ClusterRouterError::PortableSnapshotInvalid {
                actor_id: expected_actor_id.to_string(),
                reason: "invalid snapshot_digest format".into(),
            });
        }
        if let Some(expected_mod) = expected_module_blake3
            && self.module_blake3 != expected_mod
        {
            return Err(ClusterRouterError::ModuleDigestMismatch {
                actor_id: expected_actor_id.to_string(),
                expected: expected_mod.to_string(),
                actual: self.module_blake3.clone(),
            });
        }
        if self.linear_memory_pages == 0 || self.linear_memory_pages > MAX_PORTABLE_MEMORY_PAGES {
            return Err(ClusterRouterError::PortableSnapshotInvalid {
                actor_id: expected_actor_id.to_string(),
                reason: format!(
                    "linear_memory_pages {} out of bounds 1..={MAX_PORTABLE_MEMORY_PAGES}",
                    self.linear_memory_pages
                ),
            });
        }
        let expected_len = (self.linear_memory_pages as usize).checked_mul(WASM_PAGE_SIZE_BYTES).ok_or_else(|| {
            ClusterRouterError::PortableSnapshotInvalid {
                actor_id: expected_actor_id.to_string(),
                reason: "linear memory size overflow".into(),
            }
        })?;
        if self.linear_memory.len() != expected_len {
            return Err(ClusterRouterError::PortableSnapshotInvalid {
                actor_id: expected_actor_id.to_string(),
                reason: format!("linear memory length {} != expected {expected_len}", self.linear_memory.len()),
            });
        }
        let observed_mem_digest = blake3_ref(&self.linear_memory);
        if observed_mem_digest != self.linear_memory_blake3 {
            return Err(ClusterRouterError::PortableSnapshotInvalid {
                actor_id: expected_actor_id.to_string(),
                reason: format!(
                    "linear_memory_blake3 mismatch: expected {}, observed {observed_mem_digest}",
                    self.linear_memory_blake3
                ),
            });
        }
        for pair in self.globals_canonical.windows(2) {
            if pair[0].name >= pair[1].name {
                return Err(ClusterRouterError::PortableSnapshotInvalid {
                    actor_id: expected_actor_id.to_string(),
                    reason: "globals_canonical must be strictly sorted with unique names".into(),
                });
            }
        }
        let observed_digest = self.compute_digest();
        if observed_digest != self.snapshot_digest {
            return Err(ClusterRouterError::PortableSnapshotInvalid {
                actor_id: expected_actor_id.to_string(),
                reason: format!(
                    "snapshot_digest mismatch: expected {}, observed {observed_digest}",
                    self.snapshot_digest
                ),
            });
        }
        Ok(())
    }
}

/// Signed/sealed receipt emitted on a lease-fenced cross-ISA portable actor migration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrossIsaMigrationReceiptV1 {
    pub schema: String,
    pub actor_id: String,
    pub source_node: String,
    pub source_arch: NodeArch,
    pub target_node: String,
    pub target_arch: NodeArch,
    pub previous_epoch: u64,
    pub new_epoch: u64,
    pub module_blake3: String,
    pub snapshot_digest: String,
    pub linear_memory_blake3: String,
    pub linear_memory_pages: u32,
    pub committed_seq: u64,
    pub preserved_idempotency_keys: usize,
    pub freeze_latency_ticks: u64,
    pub freeze_latency_micros: u64,
    pub is_cross_isa: bool,
    pub lease: ActorPlacementLease,
    pub receipt_digest: String,
}

/// Operational state of a cluster node tracked by [`ClusterActorRouter`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClusterNodeState {
    Healthy,
    Partitioned,
    Crashed,
    Draining,
}

impl ClusterNodeState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Partitioned => "partitioned",
            Self::Crashed => "crashed",
            Self::Draining => "draining",
        }
    }
}

/// Monotonic epoch-fenced placement lease assigning one actor to exactly one owner node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorPlacementLease {
    pub actor_id: String,
    pub owner_node: String,
    pub placement_epoch: u64,
    pub granted_tick: u64,
    pub expires_at_tick: u64,
    pub fence_digest: String,
}

impl ActorPlacementLease {
    /// Returns `true` when the lease is active at logical `tick` (`tick < expires_at_tick`).
    pub const fn is_active_at(&self, tick: u64) -> bool {
        tick < self.expires_at_tick
    }

    /// Returns `true` when the lease has expired at logical `tick` (`tick >= expires_at_tick`).
    pub const fn is_expired_at(&self, tick: u64) -> bool {
        tick >= self.expires_at_tick
    }
}

/// Committed durable log entry for an addressable actor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorLogEntry {
    pub actor_id: String,
    pub seq: u64,
    pub placement_epoch: u64,
    pub owner_node: String,
    pub command_id: String,
    pub payload: Vec<u8>,
    pub after_state_bytes: Vec<u8>,
    pub after_state_ref: String,
    pub effect_ref: String,
    pub effect_response_ref: String,
    pub output_ref: String,
}

/// Parameter bundle for executing a fenced command on a cluster node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActorExecutionRequest<'a> {
    pub actor_id: &'a str,
    pub node_id: &'a str,
    pub presented_epoch: u64,
    pub command_id: &'a str,
    pub payload: &'a [u8],
    pub now_tick: u64,
}

/// Durable snapshot checkpoint for an actor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorSnapshot {
    pub actor_id: String,
    pub last_seq: u64,
    pub state_bytes: Vec<u8>,
    pub state_ref: String,
}

/// Structured cause of automatic actor quarantine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuarantineReason {
    ActorTrap {
        detail: String,
    },
    BudgetExceeded {
        budget_kind: String,
        observed: u64,
        limit: u64,
    },
    ReplayDivergence {
        expected_state_ref: String,
        actual_state_ref: String,
    },
}

impl QuarantineReason {
    pub const fn kind_str(&self) -> &'static str {
        match self {
            Self::ActorTrap { .. } => "actor-trap",
            Self::BudgetExceeded { .. } => "budget-exceeded",
            Self::ReplayDivergence { .. } => "replay-divergence",
        }
    }

    pub fn detail_string(&self) -> String {
        match self {
            Self::ActorTrap { detail } => detail.clone(),
            Self::BudgetExceeded {
                budget_kind,
                observed,
                limit,
            } => format!("{budget_kind}:observed={observed}:limit={limit}"),
            Self::ReplayDivergence {
                expected_state_ref,
                actual_state_ref,
            } => format!("expected={expected_state_ref}:actual={actual_state_ref}"),
        }
    }
}

/// Sealed replay capsule emitted automatically when an actor traps, breaches budget,
/// or diverges during execution/failover replay.
///
/// [`QuarantineReplayCapsule::canonical_value`] encodes the exact Preserves record
/// ingested by `molten-playback` (`first_divergence` inspection) and `molten-world-replay`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuarantineReplayCapsule {
    pub schema: String,
    pub capsule_ref: String,
    pub actor_id: String,
    pub node_id: String,
    pub placement_epoch: u64,
    pub failed_seq: u64,
    pub reason: QuarantineReason,
    pub expected_state_ref: String,
    pub actual_state_ref: String,
    pub input_ref: String,
    pub effect_request_ref: String,
    pub effect_response_ref: String,
    pub policy_decision_ref: String,
    pub action_ref: String,
    pub receipt_ref: String,
    pub output_ref: String,
    pub replayed_log_len: usize,
}

impl QuarantineReplayCapsule {
    /// Encodes the capsule as a canonical Preserves record for `molten-playback`
    /// and `molten-world-replay` ingestion.
    pub fn canonical_value(&self) -> IOValue {
        molten_preserves_shell::record(QUARANTINE_CAPSULE_RECORD_LABEL, vec![
            molten_preserves_shell::string(&self.schema),
            molten_preserves_shell::string(&self.actor_id),
            molten_preserves_shell::string(&self.node_id),
            molten_preserves_shell::u64_value(self.placement_epoch),
            molten_preserves_shell::u64_value(self.failed_seq),
            molten_preserves_shell::string(self.reason.kind_str()),
            molten_preserves_shell::string(self.reason.detail_string()),
            molten_preserves_shell::string(&self.expected_state_ref),
            molten_preserves_shell::string(&self.actual_state_ref),
            molten_preserves_shell::string(&self.input_ref),
            molten_preserves_shell::string(&self.effect_request_ref),
            molten_preserves_shell::string(&self.effect_response_ref),
            molten_preserves_shell::string(&self.policy_decision_ref),
            molten_preserves_shell::string(&self.action_ref),
            molten_preserves_shell::string(&self.receipt_ref),
            molten_preserves_shell::string(&self.output_ref),
        ])
    }
}

/// Output produced by applying one deterministic actor command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorStepResult {
    pub new_state: Vec<u8>,
    pub effect_request_ref: String,
    pub effect_response_ref: String,
    pub output_ref: String,
}

/// Deterministic actor state-transition port executed under [`ClusterActorRouter`] fencing.
pub trait ClusterActorHandler {
    fn apply(&mut self, state: &[u8], command_id: &str, payload: &[u8]) -> Result<ActorStepResult, QuarantineReason>;
}

/// Receipt returned when an actor command commits or is deduplicated cleanly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActorExecutionReceipt {
    pub actor_id: String,
    pub node_id: String,
    pub placement_epoch: u64,
    pub seq: u64,
    pub command_id: String,
    pub after_state_ref: String,
    pub output_ref: String,
    pub deduplicated: bool,
}

/// Receipt emitted on a lease-fenced failover or graceful drain/failback (`B -> C` or `C -> B`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailoverReceipt {
    pub actor_id: String,
    pub previous_owner: String,
    pub previous_epoch: u64,
    pub new_owner: String,
    pub new_epoch: u64,
    pub replayed_entries: usize,
    pub verified_state_ref: String,
    pub lease: ActorPlacementLease,
}

/// Fail-closed errors returned by [`ClusterActorRouter`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClusterRouterError {
    ZeroLeaseDuration,
    UnknownNode(String),
    NodeUnavailable {
        node_id: String,
        state: ClusterNodeState,
    },
    UnknownActor(String),
    ActorAlreadyPlaced(String),
    ActorQuarantined {
        actor_id: String,
        capsule_ref: String,
    },
    StalePlacementEpoch {
        actor_id: String,
        node_id: String,
        presented_epoch: u64,
        current_epoch: u64,
    },
    NotLeaseOwner {
        actor_id: String,
        presented_node: String,
        actual_owner: String,
    },
    LeaseNotExpired {
        actor_id: String,
        current_owner: String,
        expires_at_tick: u64,
        now_tick: u64,
    },
    LeaseExpired {
        actor_id: String,
        owner_node: String,
        expires_at_tick: u64,
        now_tick: u64,
    },
    SameSourceAndTargetNode(String),
    EpochOverflow {
        actor_id: String,
    },
    SequenceOverflow {
        actor_id: String,
    },
    ModuleDigestMismatch {
        actor_id: String,
        expected: String,
        actual: String,
    },
    PortableSnapshotInvalid {
        actor_id: String,
        reason: String,
    },
    StaleSnapshotSequence {
        actor_id: String,
        snapshot_seq: u64,
        committed_seq: u64,
    },
    Quarantined(Box<QuarantineReplayCapsule>),
}

impl fmt::Display for ClusterRouterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroLeaseDuration => f.write_str("lease duration must be strictly positive"),
            Self::UnknownNode(node) => write!(f, "unknown cluster node '{node}'"),
            Self::NodeUnavailable { node_id, state } => {
                write!(f, "cluster node '{node_id}' is unavailable (state={})", state.as_str())
            }
            Self::UnknownActor(actor) => write!(f, "unknown actor '{actor}'"),
            Self::ActorAlreadyPlaced(actor) => write!(f, "actor '{actor}' is already placed"),
            Self::ActorQuarantined { actor_id, capsule_ref } => {
                write!(f, "actor '{actor_id}' is quarantined (capsule={capsule_ref})")
            }
            Self::StalePlacementEpoch {
                actor_id,
                node_id,
                presented_epoch,
                current_epoch,
            } => write!(
                f,
                "stale placement epoch for actor '{actor_id}' on node '{node_id}': presented {presented_epoch}, current {current_epoch}"
            ),
            Self::NotLeaseOwner {
                actor_id,
                presented_node,
                actual_owner,
            } => write!(f, "node '{presented_node}' is not lease owner of actor '{actor_id}' (owner='{actual_owner}')"),
            Self::LeaseNotExpired {
                actor_id,
                current_owner,
                expires_at_tick,
                now_tick,
            } => write!(
                f,
                "lease for actor '{actor_id}' on '{current_owner}' has not expired (now={now_tick}, expires={expires_at_tick})"
            ),
            Self::LeaseExpired {
                actor_id,
                owner_node,
                expires_at_tick,
                now_tick,
            } => write!(
                f,
                "lease for actor '{actor_id}' on '{owner_node}' expired at tick {expires_at_tick} (now={now_tick})"
            ),
            Self::SameSourceAndTargetNode(node) => {
                write!(f, "failback source and target node must be distinct (both '{node}')")
            }
            Self::EpochOverflow { actor_id } => {
                write!(f, "placement epoch overflow for actor '{actor_id}'")
            }
            Self::SequenceOverflow { actor_id } => {
                write!(f, "sequence counter overflow for actor '{actor_id}'")
            }
            Self::ModuleDigestMismatch {
                actor_id,
                expected,
                actual,
            } => write!(f, "module_blake3 mismatch for actor '{actor_id}': expected {expected}, got {actual}"),
            Self::PortableSnapshotInvalid { actor_id, reason } => {
                write!(f, "invalid portable snapshot for actor '{actor_id}': {reason}")
            }
            Self::StaleSnapshotSequence {
                actor_id,
                snapshot_seq,
                committed_seq,
            } => write!(
                f,
                "stale snapshot sequence for actor '{actor_id}': snapshot seq {snapshot_seq} < committed seq {committed_seq}"
            ),
            Self::Quarantined(capsule) => write!(
                f,
                "actor '{}' quarantined on '{}' at epoch {} seq {} ({})",
                capsule.actor_id,
                capsule.node_id,
                capsule.placement_epoch,
                capsule.failed_seq,
                capsule.reason.kind_str()
            ),
        }
    }
}

impl std::error::Error for ClusterRouterError {}

#[derive(Clone, Debug)]
struct NodeLocalReplica {
    last_seq: u64,
    state_bytes: Vec<u8>,
}

/// Multi-node actor placement router enforcing monotonic epoch fencing, lease-gated
/// deterministic `B -> C -> B` failover, idempotent replay, and automatic quarantine.
pub struct ClusterActorRouter {
    lease_duration_ticks: u64,
    nodes: BTreeMap<String, ClusterNodeState>,
    node_arches: BTreeMap<String, NodeArch>,
    leases: BTreeMap<String, ActorPlacementLease>,
    actor_modules: BTreeMap<String, String>,
    initial_states: BTreeMap<String, Vec<u8>>,
    committed_logs: BTreeMap<String, Vec<ActorLogEntry>>,
    snapshots: BTreeMap<String, ActorSnapshot>,
    portable_snapshots: BTreeMap<String, PortableActorSnapshotV1>,
    migration_receipts: Vec<CrossIsaMigrationReceiptV1>,
    node_replicas: BTreeMap<(String, String), NodeLocalReplica>,
    applied_commands: BTreeMap<(String, String), ActorExecutionReceipt>,
    quarantines: BTreeMap<String, QuarantineReplayCapsule>,
}

impl ClusterActorRouter {
    /// Creates a new router with a fixed logical lease duration in ticks.
    pub fn new(lease_duration_ticks: u64) -> Result<Self, ClusterRouterError> {
        if lease_duration_ticks == 0 {
            return Err(ClusterRouterError::ZeroLeaseDuration);
        }
        Ok(Self {
            lease_duration_ticks,
            nodes: BTreeMap::new(),
            node_arches: BTreeMap::new(),
            leases: BTreeMap::new(),
            actor_modules: BTreeMap::new(),
            initial_states: BTreeMap::new(),
            committed_logs: BTreeMap::new(),
            snapshots: BTreeMap::new(),
            portable_snapshots: BTreeMap::new(),
            migration_receipts: Vec::new(),
            node_replicas: BTreeMap::new(),
            applied_commands: BTreeMap::new(),
            quarantines: BTreeMap::new(),
        })
    }

    /// Registers a healthy cluster node with default [`NodeArch::X86_64Linux`] metadata.
    pub fn register_node(&mut self, node_id: impl Into<String>) {
        self.register_node_with_arch(node_id, NodeArch::X86_64Linux);
    }

    /// Registers a healthy cluster node with explicit ISA/OS [`NodeArch`] metadata.
    pub fn register_node_with_arch(&mut self, node_id: impl Into<String>, arch: NodeArch) {
        let node_id = node_id.into();
        self.nodes.insert(node_id.clone(), ClusterNodeState::Healthy);
        self.node_arches.insert(node_id, arch);
    }

    /// Returns a registered node's [`NodeArch`] metadata.
    pub fn node_arch(&self, node_id: &str) -> Option<NodeArch> {
        self.node_arches.get(node_id).copied()
    }

    /// Pins the canonical `module_blake3` digest for a placed actor so cross-ISA migrations
    /// enforce exact module parity fail-closed.
    pub fn pin_actor_module(
        &mut self,
        actor_id: &str,
        module_blake3: impl Into<String>,
    ) -> Result<(), ClusterRouterError> {
        self.ensure_not_quarantined(actor_id)?;
        let _ = self.require_lease(actor_id)?;
        let digest = module_blake3.into();
        if !is_valid_blake3_ref(&digest) {
            return Err(ClusterRouterError::PortableSnapshotInvalid {
                actor_id: actor_id.to_string(),
                reason: "invalid module_blake3 digest format".into(),
            });
        }
        self.actor_modules.insert(actor_id.to_string(), digest);
        Ok(())
    }

    /// Returns the pinned `module_blake3` digest for `actor_id`, if any.
    pub fn actor_module_blake3(&self, actor_id: &str) -> Option<&str> {
        self.actor_modules.get(actor_id).map(String::as_str)
    }

    /// Returns the latest verified [`PortableActorSnapshotV1`] stored for `actor_id`.
    pub fn portable_snapshot(&self, actor_id: &str) -> Option<&PortableActorSnapshotV1> {
        self.portable_snapshots.get(actor_id)
    }

    /// Returns all emitted [`CrossIsaMigrationReceiptV1`] records in chronological order.
    pub fn migration_receipts(&self) -> &[CrossIsaMigrationReceiptV1] {
        &self.migration_receipts
    }

    /// Updates a registered node's operational state (e.g. `Crashed`, `Partitioned`, `Healthy`,
    /// `Draining`).
    pub fn set_node_state(&mut self, node_id: &str, state: ClusterNodeState) -> Result<(), ClusterRouterError> {
        let Some(entry) = self.nodes.get_mut(node_id) else {
            return Err(ClusterRouterError::UnknownNode(node_id.to_string()));
        };
        *entry = state;
        if matches!(state, ClusterNodeState::Crashed) {
            self.node_replicas.retain(|(node, _), _| node != node_id);
        }
        Ok(())
    }

    /// Returns a node's current state.
    pub fn node_state(&self, node_id: &str) -> Option<ClusterNodeState> {
        self.nodes.get(node_id).copied()
    }

    /// Places a new addressable actor on `owner_node` at monotonic `placement_epoch = 1`.
    pub fn place_actor(
        &mut self,
        actor_id: impl Into<String>,
        owner_node: impl Into<String>,
        initial_state: Vec<u8>,
        now_tick: u64,
    ) -> Result<ActorPlacementLease, ClusterRouterError> {
        let actor_id = actor_id.into();
        let owner_node = owner_node.into();
        self.require_healthy_node(&owner_node)?;
        if self.leases.contains_key(&actor_id) {
            return Err(ClusterRouterError::ActorAlreadyPlaced(actor_id));
        }
        let state_ref = blake3_ref(&initial_state);
        let lease = build_lease(&actor_id, &owner_node, 1, now_tick, self.lease_duration_ticks);
        self.leases.insert(actor_id.clone(), lease.clone());
        self.initial_states.insert(actor_id.clone(), initial_state.clone());
        self.committed_logs.insert(actor_id.clone(), Vec::new());
        self.snapshots.insert(actor_id.clone(), ActorSnapshot {
            actor_id: actor_id.clone(),
            last_seq: 0,
            state_bytes: initial_state.clone(),
            state_ref,
        });
        self.node_replicas.insert((owner_node, actor_id), NodeLocalReplica {
            last_seq: 0,
            state_bytes: initial_state,
        });
        Ok(lease)
    }

    /// Returns the active placement lease for `actor_id`.
    pub fn lease(&self, actor_id: &str) -> Option<&ActorPlacementLease> {
        self.leases.get(actor_id)
    }

    /// Returns the committed durable log for `actor_id`.
    pub fn committed_log(&self, actor_id: &str) -> Option<&[ActorLogEntry]> {
        self.committed_logs.get(actor_id).map(Vec::as_slice)
    }

    /// Returns the current durable snapshot for `actor_id`.
    pub fn snapshot(&self, actor_id: &str) -> Option<&ActorSnapshot> {
        self.snapshots.get(actor_id)
    }

    /// Returns all emitted [`QuarantineReplayCapsule`] records indexed by `actor_id`.
    pub fn quarantines(&self) -> &BTreeMap<String, QuarantineReplayCapsule> {
        &self.quarantines
    }

    /// Renews an actor's placement lease for the current healthy owner at the exact current epoch.
    pub fn renew_lease(
        &mut self,
        actor_id: &str,
        node_id: &str,
        presented_epoch: u64,
        now_tick: u64,
    ) -> Result<ActorPlacementLease, ClusterRouterError> {
        self.ensure_not_quarantined(actor_id)?;
        self.require_healthy_node(node_id)?;
        let current = self.require_lease(actor_id)?.clone();
        validate_epoch_and_owner(&current, node_id, presented_epoch)?;
        if current.is_expired_at(now_tick) {
            return Err(ClusterRouterError::LeaseExpired {
                actor_id: actor_id.to_string(),
                owner_node: current.owner_node,
                expires_at_tick: current.expires_at_tick,
                now_tick,
            });
        }
        let renewed = build_lease(actor_id, node_id, current.placement_epoch, now_tick, self.lease_duration_ticks);
        self.leases.insert(actor_id.to_string(), renewed.clone());
        Ok(renewed)
    }

    /// Executes one command against `req.actor_id` on `req.node_id` under strict epoch + lease
    /// fencing.
    ///
    /// - Rejects stale epochs with [`ClusterRouterError::StalePlacementEpoch`].
    /// - Deduplicates already-committed `command_id`s with zero duplicate side effects.
    /// - Automatically emits a [`QuarantineReplayCapsule`] on actor trap, budget breach, or
    ///   divergence.
    pub fn execute_on_node<H: ClusterActorHandler>(
        &mut self,
        req: &ActorExecutionRequest<'_>,
        handler: &mut H,
    ) -> Result<ActorExecutionReceipt, ClusterRouterError> {
        let actor_id = req.actor_id;
        let node_id = req.node_id;
        let command_id = req.command_id;
        let payload = req.payload;
        self.ensure_not_quarantined(actor_id)?;
        let current = self.require_lease(actor_id)?.clone();
        validate_epoch_and_owner(&current, node_id, req.presented_epoch)?;
        self.require_healthy_node(node_id)?;
        if current.is_expired_at(req.now_tick) {
            return Err(ClusterRouterError::LeaseExpired {
                actor_id: actor_id.to_string(),
                owner_node: current.owner_node,
                expires_at_tick: current.expires_at_tick,
                now_tick: req.now_tick,
            });
        }

        if let Some(existing) = self.applied_commands.get(&(actor_id.to_string(), command_id.to_string())) {
            let mut dedup = existing.clone();
            dedup.deduplicated = true;
            return Ok(dedup);
        }

        let snapshot = self
            .snapshots
            .get(actor_id)
            .ok_or_else(|| ClusterRouterError::UnknownActor(actor_id.to_string()))?
            .clone();
        let next_seq = snapshot.last_seq.checked_add(1).ok_or_else(|| ClusterRouterError::SequenceOverflow {
            actor_id: actor_id.to_string(),
        })?;
        let input_ref = blake3_ref(payload);

        match handler.apply(&snapshot.state_bytes, command_id, payload) {
            Ok(step) => {
                let after_state_ref = blake3_ref(&step.new_state);
                let entry = ActorLogEntry {
                    actor_id: actor_id.to_string(),
                    seq: next_seq,
                    placement_epoch: current.placement_epoch,
                    owner_node: node_id.to_string(),
                    command_id: command_id.to_string(),
                    payload: payload.to_vec(),
                    after_state_bytes: step.new_state.clone(),
                    after_state_ref: after_state_ref.clone(),
                    effect_ref: step.effect_request_ref,
                    effect_response_ref: step.effect_response_ref,
                    output_ref: step.output_ref.clone(),
                };
                if let Some(log) = self.committed_logs.get_mut(actor_id) {
                    log.push(entry);
                }
                self.snapshots.insert(actor_id.to_string(), ActorSnapshot {
                    actor_id: actor_id.to_string(),
                    last_seq: next_seq,
                    state_bytes: step.new_state.clone(),
                    state_ref: after_state_ref.clone(),
                });
                self.node_replicas.insert((node_id.to_string(), actor_id.to_string()), NodeLocalReplica {
                    last_seq: next_seq,
                    state_bytes: step.new_state,
                });
                let receipt = ActorExecutionReceipt {
                    actor_id: actor_id.to_string(),
                    node_id: node_id.to_string(),
                    placement_epoch: current.placement_epoch,
                    seq: next_seq,
                    command_id: command_id.to_string(),
                    after_state_ref,
                    output_ref: step.output_ref,
                    deduplicated: false,
                };
                self.applied_commands.insert((actor_id.to_string(), command_id.to_string()), receipt.clone());
                Ok(receipt)
            }
            Err(reason) => {
                let (expected_ref, actual_ref) = match &reason {
                    QuarantineReason::ReplayDivergence {
                        expected_state_ref,
                        actual_state_ref,
                    } => (expected_state_ref.clone(), actual_state_ref.clone()),
                    _ => (
                        snapshot.state_ref.clone(),
                        domain_ref("aspen.quarantine-state.v1", &[
                            actor_id.as_bytes(),
                            command_id.as_bytes(),
                            reason.detail_string().as_bytes(),
                        ]),
                    ),
                };
                let log_len = self.committed_logs.get(actor_id).map_or(0, Vec::len);
                let capsule = build_quarantine_capsule(QuarantineCapsuleInput {
                    actor_id,
                    node_id,
                    placement_epoch: current.placement_epoch,
                    failed_seq: next_seq,
                    lease_fence_digest: &current.fence_digest,
                    command_id,
                    reason,
                    expected_state_ref: expected_ref,
                    actual_state_ref: actual_ref,
                    input_ref,
                    effect_request_ref: domain_ref("aspen.actor-effect-request.v1", &[
                        actor_id.as_bytes(),
                        command_id.as_bytes(),
                        payload,
                    ]),
                    effect_response_ref: domain_ref("aspen.actor-effect-response.v1", &[
                        node_id.as_bytes(),
                        &current.placement_epoch.to_le_bytes(),
                        &next_seq.to_le_bytes(),
                        command_id.as_bytes(),
                    ]),
                    output_ref: domain_ref("aspen.actor-output.v1", &[
                        actor_id.as_bytes(),
                        &next_seq.to_le_bytes(),
                        command_id.as_bytes(),
                    ]),
                    replayed_log_len: log_len,
                });
                self.quarantines.insert(actor_id.to_string(), capsule.clone());
                Err(ClusterRouterError::Quarantined(Box::new(capsule)))
            }
        }
    }

    /// Fails over `actor_id` to `target_node` once the previous lease has expired (or the
    /// previous owner is `Draining`), replaying the committed log/snapshot onto `target_node`
    /// and advancing `placement_epoch` monotonically.
    pub fn failover_actor<H: ClusterActorHandler>(
        &mut self,
        actor_id: &str,
        target_node: &str,
        now_tick: u64,
        replay_handler: &mut H,
    ) -> Result<FailoverReceipt, ClusterRouterError> {
        self.ensure_not_quarantined(actor_id)?;
        self.require_healthy_node(target_node)?;
        let current = self.require_lease(actor_id)?.clone();
        let owner_is_draining = self.nodes.get(&current.owner_node) == Some(&ClusterNodeState::Draining);
        if !owner_is_draining && !current.is_expired_at(now_tick) {
            return Err(ClusterRouterError::LeaseNotExpired {
                actor_id: actor_id.to_string(),
                current_owner: current.owner_node,
                expires_at_tick: current.expires_at_tick,
                now_tick,
            });
        }
        self.transfer_ownership(actor_id, &current, target_node, now_tick, replay_handler)
    }

    /// Performs a graceful drain and failback (`C -> B`) after `target_node` recovers and
    /// rejoins healthy, guaranteeing zero duplicate side effects and monotonic epoch fencing.
    pub fn drain_and_failback<H: ClusterActorHandler>(
        &mut self,
        actor_id: &str,
        source_node: &str,
        target_node: &str,
        now_tick: u64,
        replay_handler: &mut H,
    ) -> Result<FailoverReceipt, ClusterRouterError> {
        self.ensure_not_quarantined(actor_id)?;
        if source_node == target_node {
            return Err(ClusterRouterError::SameSourceAndTargetNode(source_node.to_string()));
        }
        self.require_healthy_node(source_node)?;
        self.require_healthy_node(target_node)?;
        let current = self.require_lease(actor_id)?.clone();
        if current.owner_node != source_node {
            return Err(ClusterRouterError::NotLeaseOwner {
                actor_id: actor_id.to_string(),
                presented_node: source_node.to_string(),
                actual_owner: current.owner_node,
            });
        }
        self.set_node_state(source_node, ClusterNodeState::Draining)?;
        let result = self.transfer_ownership(actor_id, &current, target_node, now_tick, replay_handler);
        self.set_node_state(source_node, ClusterNodeState::Healthy)?;
        result
    }

    /// Performs a live, lease-fenced cross-ISA actor migration using an architecture-neutral
    /// [`PortableActorSnapshotV1`] (`x86_64-linux <-> aarch64-linux`).
    ///
    /// Enforces monotonic placement epoch fencing, verifies `PortableActorSnapshotV1` integrity
    /// and `module_blake3` parity fail-closed, preserves idempotency dedup keys across the
    /// migration boundary (ZERO duplicate side effects), and emits a sealed
    /// [`CrossIsaMigrationReceiptV1`].
    pub fn migrate_actor_portable(
        &mut self,
        actor_id: &str,
        source_node: &str,
        target_node: &str,
        snapshot: PortableActorSnapshotV1,
        now_tick: u64,
    ) -> Result<CrossIsaMigrationReceiptV1, ClusterRouterError> {
        // Deterministic logical freeze-latency estimate in microseconds based on linear memory
        // page count and global count (zero ambient wall-clock reads).
        let estimated_micros = u64::from(snapshot.linear_memory_pages)
            .saturating_mul(180)
            .saturating_add((snapshot.globals_canonical.len() as u64).saturating_mul(15))
            .saturating_add(120);
        self.migrate_actor_portable_with_latency(
            actor_id,
            source_node,
            target_node,
            snapshot,
            now_tick,
            estimated_micros,
        )
    }

    /// Performs a live, lease-fenced cross-ISA actor migration while recording an explicit
    /// measured `freeze_latency_micros` in the emitted [`CrossIsaMigrationReceiptV1`].
    pub fn migrate_actor_portable_with_latency(
        &mut self,
        actor_id: &str,
        source_node: &str,
        target_node: &str,
        mut snapshot: PortableActorSnapshotV1,
        now_tick: u64,
        freeze_latency_micros: u64,
    ) -> Result<CrossIsaMigrationReceiptV1, ClusterRouterError> {
        self.ensure_not_quarantined(actor_id)?;
        if source_node == target_node {
            return Err(ClusterRouterError::SameSourceAndTargetNode(source_node.to_string()));
        }
        self.require_healthy_node(source_node)?;
        self.require_healthy_node(target_node)?;
        let source_arch = self
            .node_arches
            .get(source_node)
            .copied()
            .ok_or_else(|| ClusterRouterError::UnknownNode(source_node.to_string()))?;
        let target_arch = self
            .node_arches
            .get(target_node)
            .copied()
            .ok_or_else(|| ClusterRouterError::UnknownNode(target_node.to_string()))?;
        let current = self.require_lease(actor_id)?.clone();
        if current.owner_node != source_node {
            return Err(ClusterRouterError::NotLeaseOwner {
                actor_id: actor_id.to_string(),
                presented_node: source_node.to_string(),
                actual_owner: current.owner_node,
            });
        }
        if current.is_expired_at(now_tick) {
            return Err(ClusterRouterError::LeaseExpired {
                actor_id: actor_id.to_string(),
                owner_node: current.owner_node,
                expires_at_tick: current.expires_at_tick,
                now_tick,
            });
        }

        let pinned_module = self.actor_modules.get(actor_id).map(String::as_str);
        snapshot.verify(actor_id, pinned_module, Some(source_arch))?;

        let existing_snap = self
            .snapshots
            .get(actor_id)
            .ok_or_else(|| ClusterRouterError::UnknownActor(actor_id.to_string()))?
            .clone();
        if snapshot.committed_seq < existing_snap.last_seq {
            return Err(ClusterRouterError::StaleSnapshotSequence {
                actor_id: actor_id.to_string(),
                snapshot_seq: snapshot.committed_seq,
                committed_seq: existing_snap.last_seq,
            });
        }

        let new_epoch = current.placement_epoch.checked_add(1).ok_or_else(|| ClusterRouterError::EpochOverflow {
            actor_id: actor_id.to_string(),
        })?;

        // Merge any already-tracked router idempotency keys into the portable snapshot and register
        // all snapshot idempotency keys in `applied_commands` so retries on target_node execute
        // ZERO duplicate side effects.
        let existing_keys: Vec<String> =
            self.applied_commands.keys().filter(|(a, _)| a == actor_id).map(|(_, cmd)| cmd.clone()).collect();
        for key in existing_keys {
            snapshot.idempotency_keys.insert(key);
        }
        snapshot.snapshot_digest = snapshot.compute_digest();

        for cmd_id in &snapshot.idempotency_keys {
            self.applied_commands.entry((actor_id.to_string(), cmd_id.clone())).or_insert_with(|| {
                ActorExecutionReceipt {
                    actor_id: actor_id.to_string(),
                    node_id: source_node.to_string(),
                    placement_epoch: current.placement_epoch,
                    seq: snapshot.committed_seq,
                    command_id: cmd_id.clone(),
                    after_state_ref: snapshot.linear_memory_blake3.clone(),
                    output_ref: snapshot.snapshot_digest.clone(),
                    deduplicated: false,
                }
            });
        }

        // Atomically fence source_node, install verified portable state on target_node, and issue
        // monotonic lease at new_epoch.
        self.set_node_state(source_node, ClusterNodeState::Draining)?;
        self.node_replicas.remove(&(source_node.to_string(), actor_id.to_string()));
        self.actor_modules.insert(actor_id.to_string(), snapshot.module_blake3.clone());
        let next_state_bytes = if existing_snap.state_bytes.is_empty() {
            snapshot.linear_memory.clone()
        } else {
            existing_snap.state_bytes
        };
        let state_ref = blake3_ref(&next_state_bytes);
        self.snapshots.insert(actor_id.to_string(), ActorSnapshot {
            actor_id: actor_id.to_string(),
            last_seq: snapshot.committed_seq,
            state_bytes: next_state_bytes.clone(),
            state_ref,
        });
        self.node_replicas.insert((target_node.to_string(), actor_id.to_string()), NodeLocalReplica {
            last_seq: snapshot.committed_seq,
            state_bytes: next_state_bytes,
        });
        let lease = build_lease(actor_id, target_node, new_epoch, now_tick, self.lease_duration_ticks);
        self.leases.insert(actor_id.to_string(), lease.clone());
        self.set_node_state(source_node, ClusterNodeState::Healthy)?;

        let freeze_latency_ticks = now_tick.saturating_sub(current.granted_tick).min(1);
        let receipt = build_migration_receipt(MigrationReceiptInput {
            actor_id,
            source_node,
            source_arch,
            target_node,
            target_arch,
            previous_epoch: current.placement_epoch,
            new_epoch,
            snapshot: &snapshot,
            freeze_latency_ticks,
            freeze_latency_micros,
            lease,
        });
        self.portable_snapshots.insert(actor_id.to_string(), snapshot);
        self.migration_receipts.push(receipt.clone());
        Ok(receipt)
    }

    fn transfer_ownership<H: ClusterActorHandler>(
        &mut self,
        actor_id: &str,
        current: &ActorPlacementLease,
        target_node: &str,
        now_tick: u64,
        replay_handler: &mut H,
    ) -> Result<FailoverReceipt, ClusterRouterError> {
        let log = self
            .committed_logs
            .get(actor_id)
            .ok_or_else(|| ClusterRouterError::UnknownActor(actor_id.to_string()))?
            .clone();
        let snapshot = self
            .snapshots
            .get(actor_id)
            .ok_or_else(|| ClusterRouterError::UnknownActor(actor_id.to_string()))?
            .clone();
        let initial_state = self
            .initial_states
            .get(actor_id)
            .ok_or_else(|| ClusterRouterError::UnknownActor(actor_id.to_string()))?
            .clone();

        let existing_replica = self.node_replicas.get(&(target_node.to_string(), actor_id.to_string())).cloned();
        let (start_seq, mut state_bytes) = match existing_replica {
            Some(rep) if rep.last_seq <= snapshot.last_seq => (rep.last_seq, rep.state_bytes),
            _ => {
                // Replay from the actor's persisted initial_state so non-empty initial states
                // survive full failover and cold-node replay faithfully.
                if log.is_empty() {
                    (snapshot.last_seq, snapshot.state_bytes.clone())
                } else {
                    (0, initial_state)
                }
            }
        };

        let new_epoch = current.placement_epoch.checked_add(1).ok_or_else(|| ClusterRouterError::EpochOverflow {
            actor_id: actor_id.to_string(),
        })?;
        let mut replayed = 0usize;
        for entry in log.iter().filter(|e| e.seq > start_seq) {
            match replay_handler.apply(&state_bytes, &entry.command_id, &entry.payload) {
                Ok(step) => {
                    let observed_ref = blake3_ref(&step.new_state);
                    if observed_ref != entry.after_state_ref {
                        let reason = QuarantineReason::ReplayDivergence {
                            expected_state_ref: entry.after_state_ref.clone(),
                            actual_state_ref: observed_ref.clone(),
                        };
                        let capsule = build_quarantine_capsule(QuarantineCapsuleInput {
                            actor_id,
                            node_id: target_node,
                            placement_epoch: new_epoch,
                            failed_seq: entry.seq,
                            lease_fence_digest: &current.fence_digest,
                            command_id: &entry.command_id,
                            reason,
                            expected_state_ref: entry.after_state_ref.clone(),
                            actual_state_ref: observed_ref,
                            input_ref: blake3_ref(&entry.payload),
                            effect_request_ref: step.effect_request_ref,
                            effect_response_ref: step.effect_response_ref,
                            output_ref: step.output_ref,
                            replayed_log_len: replayed,
                        });
                        self.quarantines.insert(actor_id.to_string(), capsule.clone());
                        return Err(ClusterRouterError::Quarantined(Box::new(capsule)));
                    }
                    state_bytes = step.new_state;
                    replayed = replayed.saturating_add(1);
                }
                Err(reason) => {
                    let actual_ref = domain_ref("aspen.quarantine-replay-error.v1", &[
                        actor_id.as_bytes(),
                        entry.command_id.as_bytes(),
                        reason.detail_string().as_bytes(),
                    ]);
                    let capsule = build_quarantine_capsule(QuarantineCapsuleInput {
                        actor_id,
                        node_id: target_node,
                        placement_epoch: new_epoch,
                        failed_seq: entry.seq,
                        lease_fence_digest: &current.fence_digest,
                        command_id: &entry.command_id,
                        reason,
                        expected_state_ref: entry.after_state_ref.clone(),
                        actual_state_ref: actual_ref,
                        input_ref: blake3_ref(&entry.payload),
                        effect_request_ref: entry.effect_ref.clone(),
                        effect_response_ref: entry.effect_response_ref.clone(),
                        output_ref: entry.output_ref.clone(),
                        replayed_log_len: replayed,
                    });
                    self.quarantines.insert(actor_id.to_string(), capsule.clone());
                    return Err(ClusterRouterError::Quarantined(Box::new(capsule)));
                }
            }
        }

        let verified_state_ref = blake3_ref(&state_bytes);
        if verified_state_ref != snapshot.state_ref {
            let reason = QuarantineReason::ReplayDivergence {
                expected_state_ref: snapshot.state_ref.clone(),
                actual_state_ref: verified_state_ref.clone(),
            };
            let last_entry = log.last();
            let capsule = build_quarantine_capsule(QuarantineCapsuleInput {
                actor_id,
                node_id: target_node,
                placement_epoch: new_epoch,
                failed_seq: snapshot.last_seq,
                lease_fence_digest: &current.fence_digest,
                command_id: last_entry.map_or("snapshot-verification", |e| e.command_id.as_str()),
                reason,
                expected_state_ref: snapshot.state_ref.clone(),
                actual_state_ref: verified_state_ref,
                input_ref: last_entry.map_or_else(|| blake3_ref(&snapshot.state_bytes), |e| blake3_ref(&e.payload)),
                effect_request_ref: last_entry.map_or_else(
                    || {
                        domain_ref("aspen.snapshot-effect-request.v1", &[
                            actor_id.as_bytes(),
                            &snapshot.last_seq.to_le_bytes(),
                        ])
                    },
                    |e| e.effect_ref.clone(),
                ),
                effect_response_ref: last_entry.map_or_else(
                    || {
                        domain_ref("aspen.snapshot-effect-response.v1", &[
                            actor_id.as_bytes(),
                            &snapshot.last_seq.to_le_bytes(),
                        ])
                    },
                    |e| e.effect_response_ref.clone(),
                ),
                output_ref: last_entry.map_or_else(
                    || domain_ref("aspen.snapshot-output.v1", &[actor_id.as_bytes(), &snapshot.state_bytes]),
                    |e| e.output_ref.clone(),
                ),
                replayed_log_len: replayed,
            });
            self.quarantines.insert(actor_id.to_string(), capsule.clone());
            return Err(ClusterRouterError::Quarantined(Box::new(capsule)));
        }

        self.node_replicas.insert((target_node.to_string(), actor_id.to_string()), NodeLocalReplica {
            last_seq: snapshot.last_seq,
            state_bytes,
        });

        let lease = build_lease(actor_id, target_node, new_epoch, now_tick, self.lease_duration_ticks);
        self.leases.insert(actor_id.to_string(), lease.clone());
        Ok(FailoverReceipt {
            actor_id: actor_id.to_string(),
            previous_owner: current.owner_node.clone(),
            previous_epoch: current.placement_epoch,
            new_owner: target_node.to_string(),
            new_epoch,
            replayed_entries: replayed,
            verified_state_ref,
            lease,
        })
    }

    fn require_healthy_node(&self, node_id: &str) -> Result<(), ClusterRouterError> {
        let Some(&state) = self.nodes.get(node_id) else {
            return Err(ClusterRouterError::UnknownNode(node_id.to_string()));
        };
        if state != ClusterNodeState::Healthy {
            return Err(ClusterRouterError::NodeUnavailable {
                node_id: node_id.to_string(),
                state,
            });
        }
        Ok(())
    }

    fn require_lease(&self, actor_id: &str) -> Result<&ActorPlacementLease, ClusterRouterError> {
        self.leases.get(actor_id).ok_or_else(|| ClusterRouterError::UnknownActor(actor_id.to_string()))
    }

    fn ensure_not_quarantined(&self, actor_id: &str) -> Result<(), ClusterRouterError> {
        if let Some(capsule) = self.quarantines.get(actor_id) {
            return Err(ClusterRouterError::ActorQuarantined {
                actor_id: actor_id.to_string(),
                capsule_ref: capsule.capsule_ref.clone(),
            });
        }
        Ok(())
    }
}

fn validate_epoch_and_owner(
    current: &ActorPlacementLease,
    node_id: &str,
    presented_epoch: u64,
) -> Result<(), ClusterRouterError> {
    if presented_epoch != current.placement_epoch {
        return Err(ClusterRouterError::StalePlacementEpoch {
            actor_id: current.actor_id.clone(),
            node_id: node_id.to_string(),
            presented_epoch,
            current_epoch: current.placement_epoch,
        });
    }
    if current.owner_node != node_id {
        return Err(ClusterRouterError::NotLeaseOwner {
            actor_id: current.actor_id.clone(),
            presented_node: node_id.to_string(),
            actual_owner: current.owner_node.clone(),
        });
    }
    Ok(())
}

fn build_lease(
    actor_id: &str,
    owner_node: &str,
    placement_epoch: u64,
    granted_tick: u64,
    lease_duration_ticks: u64,
) -> ActorPlacementLease {
    let expires_at_tick = granted_tick.saturating_add(lease_duration_ticks);
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"aspen.actor-placement-lease.v1\0");
    hasher.update(actor_id.as_bytes());
    hasher.update(b"\0");
    hasher.update(owner_node.as_bytes());
    hasher.update(&placement_epoch.to_le_bytes());
    hasher.update(&granted_tick.to_le_bytes());
    hasher.update(&expires_at_tick.to_le_bytes());
    let fence_digest = format!("blake3:{}", hasher.finalize().to_hex());
    ActorPlacementLease {
        actor_id: actor_id.to_string(),
        owner_node: owner_node.to_string(),
        placement_epoch,
        granted_tick,
        expires_at_tick,
        fence_digest,
    }
}

struct QuarantineCapsuleInput<'a> {
    actor_id: &'a str,
    node_id: &'a str,
    placement_epoch: u64,
    failed_seq: u64,
    lease_fence_digest: &'a str,
    command_id: &'a str,
    reason: QuarantineReason,
    expected_state_ref: String,
    actual_state_ref: String,
    input_ref: String,
    effect_request_ref: String,
    effect_response_ref: String,
    output_ref: String,
    replayed_log_len: usize,
}

fn build_quarantine_capsule(input: QuarantineCapsuleInput<'_>) -> QuarantineReplayCapsule {
    let policy_decision_ref = domain_ref("aspen.quarantine-policy.v1", &[
        input.actor_id.as_bytes(),
        input.node_id.as_bytes(),
        &input.placement_epoch.to_le_bytes(),
        input.reason.kind_str().as_bytes(),
    ]);
    let action_ref = domain_ref("aspen.quarantine-action.v1", &[
        input.actor_id.as_bytes(),
        &input.failed_seq.to_le_bytes(),
        input.command_id.as_bytes(),
        input.input_ref.as_bytes(),
    ]);
    let receipt_ref = domain_ref("aspen.quarantine-receipt.v1", &[
        input.lease_fence_digest.as_bytes(),
        &input.failed_seq.to_le_bytes(),
        input.effect_request_ref.as_bytes(),
        input.effect_response_ref.as_bytes(),
    ]);

    let mut capsule = QuarantineReplayCapsule {
        schema: QUARANTINE_CAPSULE_SCHEMA_V1.to_string(),
        capsule_ref: String::new(),
        actor_id: input.actor_id.to_string(),
        node_id: input.node_id.to_string(),
        placement_epoch: input.placement_epoch,
        failed_seq: input.failed_seq,
        reason: input.reason,
        expected_state_ref: input.expected_state_ref,
        actual_state_ref: input.actual_state_ref,
        input_ref: input.input_ref,
        effect_request_ref: input.effect_request_ref,
        effect_response_ref: input.effect_response_ref,
        policy_decision_ref,
        action_ref,
        receipt_ref,
        output_ref: input.output_ref,
        replayed_log_len: input.replayed_log_len,
    };
    let canonical = capsule.canonical_value();
    capsule.capsule_ref = molten_preserves_shell::canonical_hash(&canonical).unwrap_or_else(|_| {
        domain_ref("aspen.quarantine-capsule.v1", &[capsule.actor_id.as_bytes(), &capsule.failed_seq.to_le_bytes()])
    });
    capsule
}

fn domain_ref(domain: &str, parts: &[&[u8]]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain.as_bytes());
    hasher.update(b"\0");
    for part in parts {
        hasher.update(&(part.len() as u64).to_le_bytes());
        hasher.update(part);
    }
    format!("blake3:{}", hasher.finalize().to_hex())
}

fn hash_len_prefixed(hasher: &mut blake3::Hasher, bytes: &[u8]) {
    hasher.update(&(bytes.len() as u64).to_le_bytes());
    hasher.update(bytes);
}

struct MigrationReceiptInput<'a> {
    actor_id: &'a str,
    source_node: &'a str,
    source_arch: NodeArch,
    target_node: &'a str,
    target_arch: NodeArch,
    previous_epoch: u64,
    new_epoch: u64,
    snapshot: &'a PortableActorSnapshotV1,
    freeze_latency_ticks: u64,
    freeze_latency_micros: u64,
    lease: ActorPlacementLease,
}

fn build_migration_receipt(input: MigrationReceiptInput<'_>) -> CrossIsaMigrationReceiptV1 {
    let is_cross_isa = input.source_arch != input.target_arch;
    let preserved_idempotency_keys = input.snapshot.idempotency_keys.len();
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"aspen.cross-isa-migration-receipt.v1\0");
    hash_len_prefixed(&mut hasher, CROSS_ISA_MIGRATION_RECEIPT_SCHEMA_V1.as_bytes());
    hash_len_prefixed(&mut hasher, input.actor_id.as_bytes());
    hash_len_prefixed(&mut hasher, input.source_node.as_bytes());
    hash_len_prefixed(&mut hasher, input.source_arch.as_str().as_bytes());
    hash_len_prefixed(&mut hasher, input.target_node.as_bytes());
    hash_len_prefixed(&mut hasher, input.target_arch.as_str().as_bytes());
    hasher.update(&input.previous_epoch.to_le_bytes());
    hasher.update(&input.new_epoch.to_le_bytes());
    hash_len_prefixed(&mut hasher, input.snapshot.module_blake3.as_bytes());
    hash_len_prefixed(&mut hasher, input.snapshot.snapshot_digest.as_bytes());
    hash_len_prefixed(&mut hasher, input.snapshot.linear_memory_blake3.as_bytes());
    hasher.update(&input.snapshot.linear_memory_pages.to_le_bytes());
    hasher.update(&input.snapshot.committed_seq.to_le_bytes());
    hasher.update(&(preserved_idempotency_keys as u64).to_le_bytes());
    hasher.update(&input.freeze_latency_ticks.to_le_bytes());
    hasher.update(&input.freeze_latency_micros.to_le_bytes());
    hasher.update(&[u8::from(is_cross_isa)]);
    hash_len_prefixed(&mut hasher, input.lease.fence_digest.as_bytes());
    let receipt_digest = format!("blake3:{}", hasher.finalize().to_hex());

    CrossIsaMigrationReceiptV1 {
        schema: CROSS_ISA_MIGRATION_RECEIPT_SCHEMA_V1.to_string(),
        actor_id: input.actor_id.to_string(),
        source_node: input.source_node.to_string(),
        source_arch: input.source_arch,
        target_node: input.target_node.to_string(),
        target_arch: input.target_arch,
        previous_epoch: input.previous_epoch,
        new_epoch: input.new_epoch,
        module_blake3: input.snapshot.module_blake3.clone(),
        snapshot_digest: input.snapshot.snapshot_digest.clone(),
        linear_memory_blake3: input.snapshot.linear_memory_blake3.clone(),
        linear_memory_pages: input.snapshot.linear_memory_pages,
        committed_seq: input.snapshot.committed_seq,
        preserved_idempotency_keys,
        freeze_latency_ticks: input.freeze_latency_ticks,
        freeze_latency_micros: input.freeze_latency_micros,
        is_cross_isa,
        lease: input.lease,
        receipt_digest,
    }
}

fn blake3_ref(bytes: &[u8]) -> String {
    molten_preserves_shell::content_ref_from_bytes(bytes)
}

fn is_valid_blake3_ref(digest: &str) -> bool {
    let Some(hex) = digest.strip_prefix("blake3:") else {
        return false;
    };
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct AccumulatorHandler {
        side_effects: Vec<String>,
        inject_trap_on: Option<String>,
        inject_budget_on: Option<String>,
        corrupt_replay_on: Option<String>,
    }

    impl ClusterActorHandler for AccumulatorHandler {
        fn apply(
            &mut self,
            state: &[u8],
            command_id: &str,
            payload: &[u8],
        ) -> Result<ActorStepResult, QuarantineReason> {
            if self.inject_trap_on.as_deref() == Some(command_id) {
                return Err(QuarantineReason::ActorTrap {
                    detail: format!("wasm-unreachable:{command_id}"),
                });
            }
            if self.inject_budget_on.as_deref() == Some(command_id) {
                return Err(QuarantineReason::BudgetExceeded {
                    budget_kind: "fuel".into(),
                    observed: 100_001,
                    limit: 100_000,
                });
            }
            let current = if state.len() == 8 {
                let mut buf = [0u8; 8];
                buf.copy_from_slice(state);
                u64::from_le_bytes(buf)
            } else {
                0
            };
            let delta = if payload.len() == 8 {
                let mut buf = [0u8; 8];
                buf.copy_from_slice(payload);
                u64::from_le_bytes(buf)
            } else {
                1
            };
            let next = if self.corrupt_replay_on.as_deref() == Some(command_id) {
                current.saturating_add(delta).saturating_add(999)
            } else {
                current.saturating_add(delta)
            };
            self.side_effects.push(command_id.to_string());
            let new_state = next.to_le_bytes().to_vec();
            Ok(ActorStepResult {
                effect_request_ref: blake3_ref(command_id.as_bytes()),
                effect_response_ref: blake3_ref(&new_state),
                output_ref: blake3_ref(&new_state),
                new_state,
            })
        }
    }

    fn exec_req<'a>(
        actor_id: &'a str,
        node_id: &'a str,
        presented_epoch: u64,
        command_id: &'a str,
        payload: &'a [u8],
        now_tick: u64,
    ) -> ActorExecutionRequest<'a> {
        ActorExecutionRequest {
            actor_id,
            node_id,
            presented_epoch,
            command_id,
            payload,
            now_tick,
        }
    }

    #[test]
    fn lease_fenced_b_to_c_to_b_failover_preserves_nonzero_initial_state_and_has_zero_duplicates() {
        let mut router = ClusterActorRouter::new(10).unwrap();
        router.register_node("node-a");
        router.register_node("node-b");
        router.register_node("node-c");

        // Place actor with non-zero initial state (42) to prove failover replay preserves initial_state!
        let lease_b1 = router.place_actor("actor-ledger", "node-b", 42u64.to_le_bytes().to_vec(), 0).unwrap();
        assert_eq!(lease_b1.placement_epoch, 1);

        let mut handler = AccumulatorHandler::default();
        let p5 = 5u64.to_le_bytes();
        let r1 = router
            .execute_on_node(&exec_req("actor-ledger", "node-b", 1, "cmd-1", &p5, 1), &mut handler)
            .unwrap();
        assert_eq!(r1.seq, 1);
        assert!(!r1.deduplicated);

        // Retrying cmd-1 on Node B is deduplicated with zero duplicate side effects.
        let r1_dup = router
            .execute_on_node(&exec_req("actor-ledger", "node-b", 1, "cmd-1", &p5, 2), &mut handler)
            .unwrap();
        assert!(r1_dup.deduplicated);
        assert_eq!(handler.side_effects, vec!["cmd-1"]);

        // Node B crashes at tick 3. Failover before lease expiry (tick 9) is denied!
        router.set_node_state("node-b", ClusterNodeState::Crashed).unwrap();
        let mut replay_handler = AccumulatorHandler::default();
        let too_early = router.failover_actor("actor-ledger", "node-c", 9, &mut replay_handler);
        assert!(matches!(too_early, Err(ClusterRouterError::LeaseNotExpired { .. })));

        // At tick 10 lease expires; Node C replays from initial_state (42) + cmd-1 (+5 => 47) at epoch 2.
        let failover_c = router.failover_actor("actor-ledger", "node-c", 10, &mut replay_handler).unwrap();
        assert_eq!(failover_c.previous_owner, "node-b");
        assert_eq!(failover_c.new_owner, "node-c");
        assert_eq!(failover_c.new_epoch, 2);
        assert_eq!(failover_c.replayed_entries, 1);

        // Node C commits cmd-2 (+7 => 54).
        let p7 = 7u64.to_le_bytes();
        let r2 = router
            .execute_on_node(&exec_req("actor-ledger", "node-c", 2, "cmd-2", &p7, 11), &mut handler)
            .unwrap();
        assert_eq!(r2.seq, 2);

        // drain_and_failback rejects same source/target and unhealthy source.
        assert!(matches!(
            router.drain_and_failback("actor-ledger", "node-c", "node-c", 12, &mut replay_handler),
            Err(ClusterRouterError::SameSourceAndTargetNode(_))
        ));

        // Node B recovers and tries stale epoch 1 -> rejected with StalePlacementEpoch!
        router.set_node_state("node-b", ClusterNodeState::Healthy).unwrap();
        let p1 = 1u64.to_le_bytes();
        let stale = router.execute_on_node(&exec_req("actor-ledger", "node-b", 1, "cmd-stale", &p1, 12), &mut handler);
        assert!(matches!(
            stale,
            Err(ClusterRouterError::StalePlacementEpoch {
                presented_epoch: 1,
                current_epoch: 2,
                ..
            })
        ));

        // Unhealthy source node in drain_and_failback is rejected fail-closed.
        router.set_node_state("node-c", ClusterNodeState::Partitioned).unwrap();
        assert!(matches!(
            router.drain_and_failback("actor-ledger", "node-c", "node-b", 13, &mut replay_handler),
            Err(ClusterRouterError::NodeUnavailable { .. })
        ));
        router.set_node_state("node-c", ClusterNodeState::Healthy).unwrap();

        // Graceful drain & failback C -> B at tick 13 (epoch 3), replaying from initial_state (42).
        let mut failback_replay = AccumulatorHandler::default();
        let failback_b =
            router.drain_and_failback("actor-ledger", "node-c", "node-b", 13, &mut failback_replay).unwrap();
        assert_eq!(failback_b.new_owner, "node-b");
        assert_eq!(failback_b.new_epoch, 3);
        assert_eq!(failback_b.replayed_entries, 2);

        // Node C stale epoch 2 is now fenced out too!
        let p3 = 3u64.to_le_bytes();
        let stale_c = router.execute_on_node(&exec_req("actor-ledger", "node-c", 2, "cmd-3", &p3, 14), &mut handler);
        assert!(matches!(
            stale_c,
            Err(ClusterRouterError::StalePlacementEpoch {
                presented_epoch: 2,
                current_epoch: 3,
                ..
            })
        ));

        // Retrying cmd-2 on Node B after failback is deduplicated; cmd-3 (+8 => 62) commits cleanly!
        let r2_dup = router
            .execute_on_node(&exec_req("actor-ledger", "node-b", 3, "cmd-2", &p7, 14), &mut handler)
            .unwrap();
        assert!(r2_dup.deduplicated);
        let p8 = 8u64.to_le_bytes();
        let r3 = router
            .execute_on_node(&exec_req("actor-ledger", "node-b", 3, "cmd-3", &p8, 15), &mut handler)
            .unwrap();
        assert_eq!(r3.seq, 3);
        assert_eq!(handler.side_effects, vec!["cmd-1", "cmd-2", "cmd-3"]);
        let snap = router.snapshot("actor-ledger").unwrap();
        assert_eq!(snap.state_bytes, 62u64.to_le_bytes());
    }

    #[test]
    fn trap_budget_exceeded_and_replay_divergence_emit_quarantine_replay_capsules_with_real_refs() {
        let mut router = ClusterActorRouter::new(10).unwrap();
        router.register_node("node-b");
        router.register_node("node-c");
        let p1 = 1u64.to_le_bytes();
        let p4 = 4u64.to_le_bytes();

        // 1. Actor trap -> automatic quarantine capsule with real execution-derived BLAKE3 refs.
        router.place_actor("actor-trap", "node-b", 0u64.to_le_bytes().to_vec(), 0).unwrap();
        let mut trap_h = AccumulatorHandler {
            inject_trap_on: Some("bad-cmd".into()),
            ..Default::default()
        };
        let err = router
            .execute_on_node(&exec_req("actor-trap", "node-b", 1, "bad-cmd", &p1, 1), &mut trap_h)
            .unwrap_err();
        let ClusterRouterError::Quarantined(capsule) = err else {
            panic!("expected quarantine capsule, got {err:?}");
        };
        assert_eq!(capsule.schema, QUARANTINE_CAPSULE_SCHEMA_V1);
        assert_eq!(capsule.reason.kind_str(), "actor-trap");
        assert!(capsule.capsule_ref.starts_with("blake3:"));
        assert_ne!(capsule.effect_request_ref, blake3_ref(b"quarantine:effect-request"));
        assert_ne!(capsule.effect_response_ref, blake3_ref(b"quarantine:effect-response"));
        assert_ne!(capsule.action_ref, blake3_ref(b"quarantine:action"));
        assert_ne!(capsule.receipt_ref, blake3_ref(b"quarantine:receipt"));
        // Subsequent execution on quarantined actor is blocked fail-closed.
        let blocked = router.execute_on_node(&exec_req("actor-trap", "node-b", 1, "ok-cmd", &p1, 2), &mut trap_h);
        assert!(matches!(blocked, Err(ClusterRouterError::ActorQuarantined { .. })));

        // 2. Budget exceeded -> automatic quarantine capsule.
        router.place_actor("actor-budget", "node-b", 0u64.to_le_bytes().to_vec(), 0).unwrap();
        let mut budget_h = AccumulatorHandler {
            inject_budget_on: Some("heavy-cmd".into()),
            ..Default::default()
        };
        let err = router
            .execute_on_node(&exec_req("actor-budget", "node-b", 1, "heavy-cmd", &p1, 1), &mut budget_h)
            .unwrap_err();
        assert!(matches!(
            err,
            ClusterRouterError::Quarantined(c) if c.reason.kind_str() == "budget-exceeded"
        ));

        // 3. Replay divergence on failover -> automatic quarantine capsule carries actual step refs!
        router.place_actor("actor-div", "node-b", 10u64.to_le_bytes().to_vec(), 0).unwrap();
        let mut good_h = AccumulatorHandler::default();
        router.execute_on_node(&exec_req("actor-div", "node-b", 1, "cmd-1", &p4, 1), &mut good_h).unwrap();
        router.set_node_state("node-b", ClusterNodeState::Crashed).unwrap();
        let mut buggy_replay = AccumulatorHandler {
            corrupt_replay_on: Some("cmd-1".into()),
            ..Default::default()
        };
        let div_err = router.failover_actor("actor-div", "node-c", 10, &mut buggy_replay).unwrap_err();
        let ClusterRouterError::Quarantined(div_cap) = div_err else {
            panic!("expected divergence quarantine capsule, got {div_err:?}");
        };
        assert_eq!(div_cap.reason.kind_str(), "replay-divergence");
        assert_ne!(div_cap.expected_state_ref, div_cap.actual_state_ref);
        assert_eq!(div_cap.effect_request_ref, blake3_ref(b"cmd-1"));
        assert_eq!(div_cap.input_ref, blake3_ref(&p4));
    }

    fn make_portable_snapshot(
        actor_id: &str,
        arch: NodeArch,
        module_blake3: &str,
        committed_seq: u64,
        keys: &[&str],
        counter: u64,
    ) -> PortableActorSnapshotV1 {
        let mut memory = vec![0u8; WASM_PAGE_SIZE_BYTES];
        memory[0..8].copy_from_slice(&counter.to_le_bytes());
        let globals = vec![
            PortableGlobalEntry {
                name: "counter".into(),
                mutable: true,
                value: PortableGlobalValue::I64(counter as i64),
            },
            PortableGlobalEntry {
                name: "turn_count".into(),
                mutable: true,
                value: PortableGlobalValue::I64(committed_seq as i64),
            },
        ];
        let idempotency_keys = keys.iter().map(|k| (*k).to_string()).collect();
        PortableActorSnapshotV1::seal(
            actor_id,
            arch,
            module_blake3,
            1,
            memory,
            globals,
            committed_seq,
            idempotency_keys,
        )
        .unwrap()
    }

    #[test]
    fn cross_isa_portable_migration_fences_epochs_preserves_idempotency_and_emits_receipts() {
        let mut router = ClusterActorRouter::new(20).unwrap();
        router.register_node_with_arch("aspen1", NodeArch::X86_64Linux);
        router.register_node_with_arch("britton-mac-pro", NodeArch::Aarch64Linux);
        router.register_node_with_arch("aspen2", NodeArch::X86_64Linux);
        assert_eq!(router.node_arch("aspen1"), Some(NodeArch::X86_64Linux));
        assert_eq!(router.node_arch("britton-mac-pro"), Some(NodeArch::Aarch64Linux));

        let module_ref = blake3_ref(b"canonical-wasm-actor-module-v1");
        let lease1 = router.place_actor("actor-wasm", "aspen1", 10u64.to_le_bytes().to_vec(), 0).unwrap();
        assert_eq!(lease1.placement_epoch, 1);
        router.pin_actor_module("actor-wasm", &module_ref).unwrap();

        let mut handler = AccumulatorHandler::default();
        let p5 = 5u64.to_le_bytes();
        let r1 = router
            .execute_on_node(&exec_req("actor-wasm", "aspen1", 1, "cmd-x86-1", &p5, 1), &mut handler)
            .unwrap();
        assert_eq!(r1.seq, 1);
        assert_eq!(handler.side_effects, vec!["cmd-x86-1"]);

        // Live cross-ISA migration: x86_64-linux (aspen1) -> aarch64-linux (britton-mac-pro).
        let snap_x86 = make_portable_snapshot(
            "actor-wasm",
            NodeArch::X86_64Linux,
            &module_ref,
            1,
            &["cmd-x86-1", "cmd-wasm-internal"],
            15,
        );
        let receipt_to_arm =
            router.migrate_actor_portable("actor-wasm", "aspen1", "britton-mac-pro", snap_x86, 2).unwrap();
        assert_eq!(receipt_to_arm.schema, CROSS_ISA_MIGRATION_RECEIPT_SCHEMA_V1);
        assert_eq!(receipt_to_arm.source_arch, NodeArch::X86_64Linux);
        assert_eq!(receipt_to_arm.target_arch, NodeArch::Aarch64Linux);
        assert!(receipt_to_arm.is_cross_isa);
        assert_eq!(receipt_to_arm.previous_epoch, 1);
        assert_eq!(receipt_to_arm.new_epoch, 2);
        assert_eq!(receipt_to_arm.preserved_idempotency_keys, 2);
        assert!(receipt_to_arm.freeze_latency_micros > 0);
        assert!(receipt_to_arm.receipt_digest.starts_with("blake3:"));

        // Stale x86_64 owner at epoch 1 is fenced out fail-closed.
        let p2 = 2u64.to_le_bytes();
        let stale = router.execute_on_node(&exec_req("actor-wasm", "aspen1", 1, "cmd-stale", &p2, 3), &mut handler);
        assert!(matches!(
            stale,
            Err(ClusterRouterError::StalePlacementEpoch {
                presented_epoch: 1,
                current_epoch: 2,
                ..
            })
        ));

        // Retrying BOTH cmd-x86-1 and snapshot-carried cmd-wasm-internal on aarch64 deduplicates!
        let dup_x86 = router
            .execute_on_node(&exec_req("actor-wasm", "britton-mac-pro", 2, "cmd-x86-1", &p5, 3), &mut handler)
            .unwrap();
        assert!(dup_x86.deduplicated);
        let dup_internal = router
            .execute_on_node(&exec_req("actor-wasm", "britton-mac-pro", 2, "cmd-wasm-internal", &p5, 3), &mut handler)
            .unwrap();
        assert!(dup_internal.deduplicated);
        assert_eq!(handler.side_effects, vec!["cmd-x86-1"]);

        // Execute new command on aarch64-linux at epoch 2.
        let p7 = 7u64.to_le_bytes();
        let r2 = router
            .execute_on_node(&exec_req("actor-wasm", "britton-mac-pro", 2, "cmd-arm-2", &p7, 4), &mut handler)
            .unwrap();
        assert_eq!(r2.seq, 2);
        assert_eq!(handler.side_effects, vec!["cmd-x86-1", "cmd-arm-2"]);

        // Migrate back aarch64-linux (britton-mac-pro) -> x86_64-linux (aspen2) at epoch 3.
        let snap_arm = make_portable_snapshot(
            "actor-wasm",
            NodeArch::Aarch64Linux,
            &module_ref,
            2,
            &["cmd-x86-1", "cmd-wasm-internal", "cmd-arm-2"],
            22,
        );
        let receipt_to_x86 =
            router.migrate_actor_portable("actor-wasm", "britton-mac-pro", "aspen2", snap_arm, 5).unwrap();
        assert_eq!(receipt_to_x86.source_arch, NodeArch::Aarch64Linux);
        assert_eq!(receipt_to_x86.target_arch, NodeArch::X86_64Linux);
        assert_eq!(receipt_to_x86.new_epoch, 3);
        assert_eq!(router.migration_receipts().len(), 2);

        // Retrying cmd-arm-2 on aspen2 deduplicates cleanly with zero duplicate side effects.
        let dup_arm = router
            .execute_on_node(&exec_req("actor-wasm", "aspen2", 3, "cmd-arm-2", &p7, 6), &mut handler)
            .unwrap();
        assert!(dup_arm.deduplicated);
        assert_eq!(handler.side_effects, vec!["cmd-x86-1", "cmd-arm-2"]);
    }

    #[test]
    fn cross_isa_portable_migration_rejects_tampering_module_mismatch_stale_and_quarantined() {
        let mut router = ClusterActorRouter::new(10).unwrap();
        router.register_node_with_arch("aspen1", NodeArch::X86_64Linux);
        router.register_node_with_arch("britton-mac-pro", NodeArch::Aarch64Linux);

        let module_ref = blake3_ref(b"module-alpha");
        let wrong_module_ref = blake3_ref(b"module-beta");
        router.place_actor("actor-sec", "aspen1", 0u64.to_le_bytes().to_vec(), 0).unwrap();
        router.pin_actor_module("actor-sec", &module_ref).unwrap();

        let mut handler = AccumulatorHandler::default();
        let p1 = 1u64.to_le_bytes();
        router.execute_on_node(&exec_req("actor-sec", "aspen1", 1, "c1", &p1, 1), &mut handler).unwrap();

        // 1. Tampered linear memory fails closed.
        let mut bad_mem = make_portable_snapshot("actor-sec", NodeArch::X86_64Linux, &module_ref, 1, &["c1"], 1);
        bad_mem.linear_memory[0] ^= 0xAA;
        assert!(matches!(
            router.migrate_actor_portable("actor-sec", "aspen1", "britton-mac-pro", bad_mem, 2),
            Err(ClusterRouterError::PortableSnapshotInvalid { .. })
        ));

        // 2. Mismatched module_blake3 fails closed.
        let bad_mod = make_portable_snapshot("actor-sec", NodeArch::X86_64Linux, &wrong_module_ref, 1, &["c1"], 1);
        assert!(matches!(
            router.migrate_actor_portable("actor-sec", "aspen1", "britton-mac-pro", bad_mod, 2),
            Err(ClusterRouterError::ModuleDigestMismatch { .. })
        ));

        // 3. Spoofed source_arch fails closed.
        let bad_arch = make_portable_snapshot("actor-sec", NodeArch::Aarch64Linux, &module_ref, 1, &["c1"], 1);
        assert!(matches!(
            router.migrate_actor_portable("actor-sec", "aspen1", "britton-mac-pro", bad_arch, 2),
            Err(ClusterRouterError::PortableSnapshotInvalid { .. })
        ));

        // 4. Stale snapshot sequence rollback fails closed.
        let stale_seq = make_portable_snapshot("actor-sec", NodeArch::X86_64Linux, &module_ref, 0, &[], 0);
        assert!(matches!(
            router.migrate_actor_portable("actor-sec", "aspen1", "britton-mac-pro", stale_seq, 2),
            Err(ClusterRouterError::StaleSnapshotSequence {
                snapshot_seq: 0,
                committed_seq: 1,
                ..
            })
        ));

        // 5. Expired source lease cannot live-migrate fail-closed.
        let valid_snap = make_portable_snapshot("actor-sec", NodeArch::X86_64Linux, &module_ref, 1, &["c1"], 1);
        assert!(matches!(
            router.migrate_actor_portable("actor-sec", "aspen1", "britton-mac-pro", valid_snap.clone(), 10),
            Err(ClusterRouterError::LeaseExpired { .. })
        ));

        // 6. Quarantined actor cannot migrate fail-closed.
        let mut trap_h = AccumulatorHandler {
            inject_trap_on: Some("boom".into()),
            ..Default::default()
        };
        assert!(matches!(
            router.execute_on_node(&exec_req("actor-sec", "aspen1", 1, "boom", &p1, 2), &mut trap_h),
            Err(ClusterRouterError::Quarantined(_))
        ));
        assert!(matches!(
            router.migrate_actor_portable("actor-sec", "aspen1", "britton-mac-pro", valid_snap, 3),
            Err(ClusterRouterError::ActorQuarantined { .. })
        ));

        // 7. N3: Uppercase hex / non-hex blake3 module pin fails closed.
        router.place_actor("actor-hex", "aspen1", 0u64.to_le_bytes().to_vec(), 0).unwrap();
        assert!(matches!(
            router.pin_actor_module("actor-hex", format!("blake3:{}", "A".repeat(64))),
            Err(ClusterRouterError::PortableSnapshotInvalid { .. })
        ));
        assert!(matches!(
            router.pin_actor_module("actor-hex", format!("blake3:{}", "z".repeat(64))),
            Err(ClusterRouterError::PortableSnapshotInvalid { .. })
        ));
    }

    #[test]
    fn b4_migrate_actor_portable_followed_by_failover_succeeds_without_false_replay_divergence() {
        let mut router = ClusterActorRouter::new(10).unwrap();
        router.register_node_with_arch("aspen1", NodeArch::X86_64Linux);
        router.register_node_with_arch("britton-mac-pro", NodeArch::Aarch64Linux);
        router.register_node_with_arch("aspen2", NodeArch::X86_64Linux);

        let module_ref = blake3_ref(b"module-b4");
        router.place_actor("actor-b4", "aspen1", 10u64.to_le_bytes().to_vec(), 0).unwrap();
        router.pin_actor_module("actor-b4", &module_ref).unwrap();

        let mut handler = AccumulatorHandler::default();
        let p5 = 5u64.to_le_bytes();
        router.execute_on_node(&exec_req("actor-b4", "aspen1", 1, "cmd-1", &p5, 1), &mut handler).unwrap();

        // Cross-ISA live migrate aspen1 (x86_64-linux) -> britton-mac-pro (aarch64-linux).
        let snap = make_portable_snapshot("actor-b4", NodeArch::X86_64Linux, &module_ref, 1, &["cmd-1"], 15);
        let migration = router.migrate_actor_portable("actor-b4", "aspen1", "britton-mac-pro", snap, 2).unwrap();
        assert_eq!(migration.new_epoch, 2);

        // Immediately crash britton-mac-pro and fail over to aspen2 after lease expiry.
        // ActorSnapshot::state_ref MUST match ActorSnapshot::state_bytes (no false ReplayDivergence!).
        router.set_node_state("britton-mac-pro", ClusterNodeState::Crashed).unwrap();
        let mut replay_handler = AccumulatorHandler::default();
        let failover = router.failover_actor("actor-b4", "aspen2", 12, &mut replay_handler).unwrap();
        assert_eq!(failover.previous_owner, "britton-mac-pro");
        assert_eq!(failover.new_owner, "aspen2");
        assert_eq!(failover.new_epoch, 3);
        assert_eq!(failover.replayed_entries, 1);
        assert!(router.quarantines().is_empty());
        assert_eq!(router.snapshot("actor-b4").unwrap().state_bytes, 15u64.to_le_bytes());
    }
}
