//! Zero-ceremony single-node personal-vault host profile (`LocalPersonalNode`).
//!
//! Provides local-first personal hosts with:
//! 1. Auto-bootstrapped `0600` user-owned local UCAN trust root persisted atomically in the
//!    `Secrets` namespace (crash-safe, symlink-refusing, strict `0600` mode verification on
//!    reopen).
//! 2. Kernel `SO_PEERCRED` peer-UID verification and short-lived session-scoped UCAN credential
//!    delegation bound to the exact `fabric-port-descriptor-v1` registry contract shared with
//!    clustered `node_service_host::installed::Owner`.
//! 3. Single-node deterministic logical-tick clock persisted atomically in the `Ledger` namespace
//!    with zero Raft quorum wait (`< 50 ms` cold start).
//! 4. Clean handoff descriptor (`ClusterUpgradeHandoff`) to upgrade onto operator-signed
//!    `service-host-trust` without changing port descriptors.

#[path = "local_personal/node.rs"]
mod host;
#[path = "local_personal/storage.rs"]
mod storage;
#[path = "local_personal/types.rs"]
mod types;

pub use host::LocalPersonalNode;
pub use types::ClusterUpgradeHandoff;
pub use types::ColdStartMetrics;
pub use types::LocalPersonalNodeConfig;
pub use types::SessionUcanDelegation;
