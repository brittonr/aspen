#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]

#[cfg(test)]
extern crate alloc;

mod bounded;

pub mod addressable_actor;

#[path = "effects/mod.rs"]
pub mod actions;
#[path = "audit/ast/grep.rs"]
pub mod ast_grep_runtime_authority_core;
#[path = "chunk/store.rs"]
pub mod blocks;
#[path = "prod/soak.rs"]
pub mod burnin;
#[path = "capability/mod.rs"]
pub mod capabilities_core;
#[path = "capability_qualification/mod.rs"]
pub mod capability_qualification;
#[path = "typed/storage.rs"]
pub mod cells;
pub mod cluster;
pub mod cluster_harness;
#[path = "preserves/rail.rs"]
pub mod codec;
#[path = "collaborationscope/mod.rs"]
pub mod collaboration_scope;
pub mod compute_capacity;
#[path = "project/config/portability.rs"]
pub mod config_portability_core;
pub mod content_replication;
pub mod content_store_adapter;
#[path = "operator/context/profile.rs"]
pub mod context_profile_core;
#[path = "protocol/session.rs"]
pub mod conversation;
pub mod coordination_delivery;
#[path = "node/identity.rs"]
pub mod credential;
#[path = "retention/mod.rs"]
pub mod custody;
#[path = "node/daemon.rs"]
pub mod daemon_core;
pub mod dag_sync;
#[path = "delivery/idempotency.rs"]
pub mod dedupe;
#[path = "authority/mod.rs"]
pub mod delegation;
#[path = "schema/identity.rs"]
pub mod descriptor;
#[path = "testing/distributed.rs"]
pub mod distributed_core;
#[path = "testing/drift.rs"]
pub mod drift_core;
#[path = "operator/gateway.rs"]
pub mod edgeway;
#[path = "project/effective/config.rs"]
pub mod effective_config_core;
#[path = "runtime/mod.rs"]
pub mod engine;
#[cfg(feature = "executable-extents")]
pub mod executable_extent;
#[path = "plugin/host.rs"]
pub mod extension;
pub mod fabric;
pub mod fabric_consistency;
pub mod fabric_crypto_identity;
pub mod fabric_durability;
pub mod fabric_execution;
pub mod fabric_membership;
pub mod fabric_observability;
pub mod fabric_simulation;
pub mod fabric_time;
pub mod fabric_transport;
#[path = "error/mod.rs"]
pub mod failures;
#[path = "testing/hardening.rs"]
pub mod hardening_core;
#[path = "catalog/mod.rs"]
pub mod inventory;
#[path = "catalog/mcp.rs"]
pub mod inventory_api;
#[path = "ledger/mod.rs"]
pub mod journal;
#[path = "node/runtime.rs"]
pub mod kernel;
#[path = "prod/readiness.rs"]
pub mod launch;
#[path = "evidence/chain.rs"]
pub mod lineage;
#[path = "provenance/mod.rs"]
pub mod lineage_meta;
#[path = "live/binding/adoption.rs"]
pub mod live_binding_adoption;
#[path = "reliability/mod.rs"]
pub mod live_reliability;
pub mod local_store;
#[path = "nixos/vm.rs"]
pub mod machine;
pub mod materialization;
#[path = "eval/cache.rs"]
pub mod memo;
#[path = "federation/mod.rs"]
pub mod mesh;
#[path = "remote/dataspace.rs"]
pub mod meshspace;
#[path = "upgrades/mod.rs"]
pub mod migrations;
#[path = "testing/multinode.rs"]
pub mod multinode_core;
#[path = "transcripts/mod.rs"]
pub mod narratives;
#[path = "node/nativesystemextension.rs"]
pub mod nativehostnode;
#[path = "iroh/exchange.rs"]
pub mod netlink;
#[path = "node/profile/config.rs"]
pub mod node_profile_config_core;
#[path = "node/service/fsm.rs"]
pub mod node_service_fsm_core;
#[path = "node/servicehost/mod.rs"]
pub mod node_service_host;
#[path = "node/servicehosting/mod.rs"]
pub mod node_service_hosting;
#[path = "node/state.rs"]
pub mod node_state;
#[path = "artifacts/mod.rs"]
pub mod objects;
#[path = "coordination/mod.rs"]
pub mod orchestration;
#[path = "peer/bootstrap.rs"]
pub mod peering;
#[path = "lifecycle/mod.rs"]
pub mod phases;
#[path = "operator/dogfood.rs"]
pub mod pilot;
#[path = "prod/pilot.rs"]
pub mod pilot_readiness;
#[path = "deterministic/replay.rs"]
pub mod playback;
pub mod profiling;
pub mod prolly_map;
#[path = "testing/prooftrace.rs"]
pub mod proof_trace_core;
#[path = "evidence/mod.rs"]
pub mod proofs;
#[path = "propagation/mod.rs"]
pub mod propagation_core;
#[path = "octet/gate.rs"]
pub mod quality;
#[path = "raft/control/plane.rs"]
pub mod quorum;
#[path = "raft/membership.rs"]
pub mod raft_membership_core;
#[path = "service/records.rs"]
pub mod registry;
#[path = "prod/release/profile.rs"]
pub mod release_profile_core;
#[path = "octet/remediation.rs"]
pub mod remediator;
#[path = "protocol/sans/io.rs"]
pub mod sans_io_protocol_core;
#[path = "schema/identity/core/pilot.rs"]
pub mod schema_identity_core_pilot;
#[cfg(feature = "spacewasm-pilot")]
#[path = "spacewasm/mod.rs"]
pub mod spacewasm;
#[path = "resources/mod.rs"]
pub mod supplies;
pub mod system_extension;
#[path = "harness/mod.rs"]
pub mod testbed;
#[path = "testing/traceability.rs"]
pub mod trace_core;
#[path = "rewrites/mod.rs"]
pub mod transforms;
#[path = "node/iroh.rs"]
pub mod transport;
#[path = "secrets/mod.rs"]
pub mod vault;
pub mod vault_authority;
#[path = "wasm/component/mod.rs"]
pub mod wasm_component;
#[path = "wasm/performance/mod.rs"]
pub mod wasm_performance;
#[path = "service/supervision.rs"]
pub mod watchdog;
#[path = "service/runtime.rs"]
pub mod worker_core;
#[path = "job/dag.rs"]
pub mod workload;
pub mod world_benchmark;
pub mod world_branch_authority;
#[path = "worldcommit/mod.rs"]
pub mod world_commit;
pub mod world_distribution;
pub mod world_faults;
pub mod world_head;
pub mod world_merge;
pub mod world_operator;
pub mod world_promotion;
pub mod world_replay;
pub mod world_snapshot;
#[cfg(feature = "doltlite-oracle")]
pub mod world_state_oracle;
#[path = "world_witness/mod.rs"]
pub mod world_witness;

#[cfg(test)]
#[path = "test/support.rs"]
pub(crate) mod test_support;
// Loopback port claims for the library's tests: Linux abstract Unix sockets and the kernel's
// ephemeral range. Mounted here, not in `test_support`, which the integration test crates share.
#[cfg(all(test, target_os = "linux"))]
#[path = "test/loopback.rs"]
pub(crate) mod test_loopback;

pub mod core_api {
    pub use molten_core::*;
}

pub mod prelude {
    pub use crate::Failure;
    pub use crate::Result;
    pub use crate::core_api::prelude::*;
}

pub use crate::failures::Failure;
pub use crate::failures::Result;

pub fn greeting() -> &'static str {
    "hello from molten"
}

#[cfg(test)]
mod tests {
    #[test]
    fn greeting_mentions_project_name() {
        assert!(super::greeting().contains("molten"));
    }
}
