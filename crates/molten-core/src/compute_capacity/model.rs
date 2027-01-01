//! Offer, reservation and allocation records shared by every capacity decision.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod offers {
    #[cfg(not(any(feature = "std", test)))]
    #[allow(unused_imports)]
    use crate::no_std_prelude::*;
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Health {
        Healthy,
        Degraded,
        Unavailable,
        Unknown,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    pub enum Granularity {
        Chip,
        MmioBundle,
        Tray,
        Mesh,
        Partition,
        Alias,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum PoolKind {
        DedicatedMemoryBytes,
        UnifiedMemoryBytes,
        Chips,
    }

    /// Observations are explicit: absence is not an assertion of zero use or full availability.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Pool {
        pub id: String,
        pub kind: PoolKind,
        pub authority_id: String,
        pub total: u64,
        pub allocatable: u64,
        pub observed_used: Option<u64>,
        pub observed_free: Option<u64>,
        pub is_observation_debited: bool,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct View {
        pub id: String,
        pub device_id: String,
        pub partition_id: Option<String>,
        pub granularity: Granularity,
        /// Physical identities, never advertised object counts. A grouping consumes each chip.
        pub backing_pools: Vec<String>,
        pub is_grouping_enforced: bool,
    }

    /// Unknown fields never match a requested runtime, architecture, backend or topology.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Compatibility {
        pub backend: Option<String>,
        pub runtime: Option<String>,
        pub architecture: Option<String>,
        pub topology: Option<String>,
        pub qualification_refs: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Offer {
        pub schema: String,
        pub host_id: String,
        pub host_incarnation: String,
        pub device_incarnation: String,
        pub provider_profile_ref: String,
        pub source_profile_ref: String,
        pub revision: u64,
        pub topology_generation: u64,
        pub observed_at: u64,
        /// Charge cursor captured by the observer, not by offer delivery. None means unknown basis.
        pub observation_charge_cursor: Option<u64>,
        pub expires_at: u64,
        pub health: Health,
        pub label_authority: crate::fabric_membership::LabelAuthority,
        pub compatibility: Compatibility,
        pub pools: Vec<Pool>,
        pub views: Vec<View>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RequiredCompatibility {
        pub backend: Option<String>,
        pub runtime: Option<String>,
        pub architecture: Option<String>,
        pub topology: Option<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Claim {
        pub pool_id: String,
        pub quantity: u64,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct ReservationInput {
        pub host_id: String,
        pub host_incarnation: String,
        pub device_incarnation: String,
        pub offer_revision: u64,
        pub topology_generation: u64,
        pub now: u64,
        pub view_id: String,
        pub granularity: Granularity,
        pub compatibility: RequiredCompatibility,
        pub minimum_label_authority: crate::fabric_membership::LabelAuthority,
        pub consumer_id: String,
        pub operation_id: String,
        pub attempt_id: String,
        pub owner_generation: u64,
        pub grant_ref: String,
        pub grant: super::GrantFacts,
        pub claims: Vec<Claim>,
        /// Existing deployment-owned allocation; its physical claims are not copied.
        pub serving_allocation_id: Option<String>,
        pub kind: AllocationKind,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum AllocationKind {
        Execution,
        ServingDeployment,
    }
}

/// Grant authority is supplied by the admitted resource owner, never inferred from a label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantFacts {
    pub grant_ref: String,
    pub consumer_id: String,
    pub is_valid: bool,
    pub is_revoked: bool,
    pub expires_at: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReservationStatus {
    Intent,
    Active,
    Quarantined,
    Released,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnforcementStrength {
    LogicalFenceOnly,
    BackendAcknowledged,
    BackendFenced,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allocation {
    pub schema: String,
    pub id: String,
    pub host_id: String,
    pub host_incarnation: String,
    pub device_incarnation: String,
    pub offer_revision: u64,
    pub topology_generation: u64,
    /// Monotonic charge identity assigned on reservation, including across releases.
    pub charge_cursor: u64,
    /// Reservation logical time, used to reject a basis falsely claiming future charges.
    pub charge_at: u64,
    pub valid_until: u64,
    pub authority_ids: Vec<String>,
    pub view_id: String,
    pub granularity: Granularity,
    pub consumer_id: String,
    pub operation_id: String,
    pub attempt_id: String,
    pub owner_generation: u64,
    pub grant_ref: String,
    pub claims: Vec<Claim>,
    pub serving_allocation_id: Option<String>,
    pub kind: AllocationKind,
    pub status: ReservationStatus,
    pub enforcement: EnforcementStrength,
    /// Exact committed activation evidence identity, retained for reconciliation replay.
    pub activation_backend_ref: Option<String>,
}

/// A shell persists the returned intent before executing any protected effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectIntent {
    PersistReservation(String),
    Activate(String),
    RequestBackendRelease(String),
    PersistRelease(String),
    Reconcile(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CapacityState {
    pub offers: alloc::collections::BTreeMap<String, Offer>,
    pub allocations: alloc::collections::BTreeMap<String, Allocation>,
    /// Durable charge sequence; a delayed offer cannot acquire a newer charge basis on delivery.
    pub charge_cursor: u64,
    /// Released records retained in FIFO order for a bounded idempotency horizon.
    /// Once evicted, an operation ID is unknown and can be admitted again by a fresh reserve.
    pub retired_allocations: alloc::collections::VecDeque<Allocation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapacityIssue {
    InvalidInput,
    Stale,
    Unavailable,
    Unsupported,
    InsufficientEvidence,
    InsufficientCapacity,
    Incompatible,
    WeakAuthority,
    RevokedGrant,
    InvalidGrant,
    WrongOwner,
    UncertainRelease,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Eligibility {
    Eligible,
    Rejected(CapacityIssue),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReservationOutcome {
    Reserved {
        allocation: Allocation,
        effects: Vec<EffectIntent>,
    },
    Existing {
        allocation: Allocation,
    },
    Rejected(CapacityIssue),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitionOutcome {
    pub state: CapacityState,
    pub decision: ReservationOutcome,
}

pub use offers::*;
