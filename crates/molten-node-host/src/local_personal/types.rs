//! Configuration, session delegation, upgrade handoff, and cold-start metrics types for
//! [`super::LocalPersonalNode`].

use std::time::Duration;

use molten_core::fabric::FabricPortBinding;
use molten_core::fabric::FabricPortDescriptor;

pub(super) const TRUST_ROOT_SECRET_BYTES: usize = 32;
pub(super) const MAX_SCOPES_PER_SESSION: usize = 64;
pub(super) const SESSION_UCAN_DOMAIN: &str = "onixresearch.molten.local-personal.session-ucan.v1";
pub(super) const UPGRADE_HANDOFF_DOMAIN: &str = "onixresearch.molten.local-personal.cluster-upgrade.v1";

/// Configuration for opening a [`super::LocalPersonalNode`].
#[derive(Debug)]
#[derive(Clone)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct LocalPersonalNodeConfig {
    /// Stable local node identifier (non-empty).
    pub node_id: String,
    /// Local POSIX UID permitted to receive `SO_PEERCRED`-delegated session
    /// credentials. When `None`, derived fail-closed from the trust-root file owner.
    pub owner_uid: Option<u32>,
    /// Positive logical-tick TTL for each delegated session UCAN credential.
    pub session_ttl_ticks: u64,
    /// Exact `fabric-port-descriptor-v1` descriptors admitted on this personal node.
    /// Validated via `molten_core::fabric::build_fabric_port_registry`, sharing
    /// the identical port contract as clustered `node_service_host::installed::Owner`.
    pub port_descriptors: Vec<FabricPortDescriptor>,
}

/// Short-lived session-scoped UCAN delegation minted by [`super::LocalPersonalNode`]
/// after verifying a local peer via `SO_PEERCRED`.
#[derive(Debug)]
#[derive(Clone)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct SessionUcanDelegation {
    /// Canonical BLAKE3 token reference MAC'd under the local `0600` trust root.
    pub token_ref: String,
    /// Canonical BLAKE3 reference of the issuing local personal trust root.
    pub trust_root_ref: String,
    /// Local node ID.
    pub node_id: String,
    /// Kernel-verified POSIX UID bound to this session credential.
    pub bound_uid: u32,
    /// Exact resolved `fabric-port-descriptor-v1` binding.
    pub binding: FabricPortBinding,
    /// Explicit, sorted, non-empty authorized scope set.
    pub scopes: Vec<String>,
    /// Inclusive logical tick at issuance.
    pub issued_at_tick: u64,
    /// Exclusive logical tick expiry.
    pub expires_at_tick: u64,
    /// Monotonic per-node session nonce.
    pub session_nonce: u64,
}

/// Explicit handoff descriptor emitted when upgrading a [`super::LocalPersonalNode`]
/// to full operator-signed cluster admission (`service-host-trust`).
#[derive(Debug)]
#[derive(Clone)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct ClusterUpgradeHandoff {
    pub handoff_ref: String,
    pub node_id: String,
    pub prior_local_trust_root_ref: String,
    pub cluster_trust_ref: String,
    pub logical_tick: u64,
    pub descriptors: Vec<FabricPortDescriptor>,
}

/// Startup telemetry recorded when [`super::LocalPersonalNode::open`] completes.
#[derive(Debug)]
#[derive(Clone)]
#[derive(Copy)]
#[derive(PartialEq)]
#[derive(Eq)]
pub struct ColdStartMetrics {
    /// Elapsed wall-clock duration of node open (target: `< 50 ms`, zero Raft wait).
    pub elapsed: Duration,
    /// Whether this open bootstrapped a brand-new `0600` local trust root.
    pub bootstrapped_trust_root: bool,
    /// Whether an existing logical tick was recovered from durable ledger state.
    pub recovered_logical_tick: bool,
    /// Always `0` for `LocalPersonalNode` (single-node, zero Raft quorum wait).
    pub raft_quorum_wait_ms: u64,
}
