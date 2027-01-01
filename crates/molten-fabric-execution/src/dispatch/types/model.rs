/// Canonical schema identifier for emitted quarantine replay capsules.
pub const QUARANTINE_CAPSULE_SCHEMA_V1: &str = "aspen.actor-quarantine-replay-capsule.v1";
/// Canonical Preserves record label for emitted quarantine replay capsules.
pub const QUARANTINE_CAPSULE_RECORD_LABEL: &str = "actor-quarantine-replay-capsule-v1";
/// Canonical schema identifier for cross-ISA live actor migration receipts.
pub const CROSS_ISA_MIGRATION_RECEIPT_SCHEMA_V1: &str = "aspen.cross-isa-migration-receipt.v1";

/// Target host ISA/OS architecture metadata attached to registered cluster nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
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

impl std::fmt::Display for NodeArch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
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
    pub freeze_ticks: u64,
    pub freeze_latency_micros: u64,
    pub is_cross_isa: bool,
    pub lease: ActorPlacementLease,
    pub receipt_digest: String,
}

/// Operational state of a cluster node tracked by [`crate::dispatch::ClusterActorRouter`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[octet::sealed_enum]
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
pub struct ActorInvocationRequest<'a> {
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
