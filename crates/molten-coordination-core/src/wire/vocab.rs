//! Coordination vocabulary: primitive services, operations, read-consistency modes, manifest
//! defaults, lease time bounds, and collection bounds.

mod nouns {
    pub const SERVICE_LOCK: &str = "lock";
    pub const SERVICE_QUEUE: &str = "queue";
    pub const SERVICE_SEMAPHORE: &str = "semaphore";
    pub const SERVICE_RATE_LIMIT: &str = "rate-limit";
    pub const SERVICE_ELECTION: &str = "election";
    pub const SERVICE_BARRIER: &str = "barrier";
    pub const SERVICE_REGISTRY: &str = "registry";

    /// Requested from the in-process control registry, `linearizable` is denied: it has no
    /// replicated read index.
    pub const READ_CONSISTENCY_LINEARIZABLE: &str = "linearizable";
    /// Committed state of one in-process registry instance: authoritative only inside that
    /// instance, with no replication and no quorum read index behind it. The default coordination
    /// mode.
    pub const READ_CONSISTENCY_LOCAL_COMMITTED: &str = "local-committed";
    pub const READ_CONSISTENCY_LOCAL_STALE: &str = "local-stale";
}

mod verbs {
    pub const OP_ACQUIRE: &str = "acquire";
    pub const OP_RELEASE: &str = "release";
    pub const OP_ENQUEUE: &str = "enqueue";
    pub const OP_DEQUEUE: &str = "dequeue";
    pub const OP_ELECT: &str = "elect";
    pub const OP_ARRIVE: &str = "arrive";
    pub const OP_REGISTER: &str = "register";
    pub const OP_UNREGISTER: &str = "unregister";
    pub const OP_READ: &str = "read";
    /// Releases a lock lease or leader term once the runtime's coordination clock reaches its
    /// expiry. It takes no payload: requests never carry time.
    pub const OP_EXPIRE: &str = "expire";
    /// Steps the current leader down; only the leader holding the current fencing token may
    /// resign.
    pub const OP_RESIGN: &str = "resign";
}

mod tuning {
    pub const DEFAULT_COORDINATION_SERVICE_ID: &str = "coordination:local";
    pub const DEFAULT_COORDINATION_QUEUE_CAPACITY: u64 = 4;
    pub const DEFAULT_COORDINATION_SEMAPHORE_CAPACITY: u64 = 2;
    pub const DEFAULT_COORDINATION_RATE_LIMIT: u64 = 2;
    pub const DEFAULT_COORDINATION_BARRIER_PARTIES: u64 = 2;

    /// Coordination time is sampled from the runtime's shell-owned clock port, once per admitted
    /// mutation, and recorded with each committed mutation as `(time_basis_ref, ticks)`. Lease
    /// lengths are measured in the ticks of that basis (nanoseconds on the live node monotonic
    /// basis).
    ///
    /// Lease length for a lock or leader term requested without `<lease ttl>`: 30 seconds on the
    /// live basis.
    pub const DEFAULT_COORDINATION_LEASE_TICKS: u64 = 30_000_000_000;
    /// Largest lease a lock or leader term may request (one hour on the live basis), so every
    /// holder eventually becomes expirable.
    pub const MAX_COORDINATION_LEASE_TICKS: u64 = 3_600_000_000_000;
    /// Last clock sample a commit may record. Above it a maximal lease would not be representable,
    /// so further mutations are denied instead of overflowing.
    pub const MAX_COORDINATION_TIME_TICKS: u64 = u64::MAX.saturating_sub(MAX_COORDINATION_LEASE_TICKS);
}

mod caps {
    pub const MAX_COORDINATION_REFS: usize = 4096;
    pub const MAX_COORDINATION_ITEMS: usize = 4096;
    pub const MAX_COORDINATION_DIAGNOSTICS: usize = 256;
    pub const MAX_COORDINATION_CHECKS: usize = 96;
    pub const MAX_COORDINATION_SERVICES: usize = 16;
    pub const MAX_COORDINATION_KEY_LEN: usize = 256;
}

pub use self::caps::*;
pub use self::nouns::*;
pub use self::tuning::*;
pub use self::verbs::*;

const _: () = assert!(MAX_COORDINATION_REFS <= 100_000);
const _: () = assert!(MAX_COORDINATION_ITEMS <= 100_000);
const _: () = assert!(MAX_COORDINATION_DIAGNOSTICS <= 10_000);
const _: () = assert!(MAX_COORDINATION_CHECKS <= 10_000);
const _: () = assert!(MAX_COORDINATION_SERVICES <= 64);
const _: () = assert!(MAX_COORDINATION_KEY_LEN <= 4096);
const _: () = assert!(DEFAULT_COORDINATION_LEASE_TICKS > 0);
const _: () = assert!(DEFAULT_COORDINATION_LEASE_TICKS <= MAX_COORDINATION_LEASE_TICKS);
