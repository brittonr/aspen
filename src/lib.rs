#![cfg_attr(molten_nightly, feature(register_tool))]
#![cfg_attr(molten_nightly, register_tool(tigerstyle))]
#![cfg_attr(not(test), forbid(unsafe_code))]

#[cfg(test)]
extern crate alloc;

mod bounded;

pub mod addressable_actor;

pub use molten_actions as actions;
pub use molten_runtime_support::ast_grep_runtime_authority_core;
#[path = "chunk/store.rs"]
pub mod blocks;
pub use molten_capabilities_shell as capabilities_core;
pub use molten_runtime_support::burnin;
pub mod capability_qualification;
pub mod cells;
pub use molten_evidence_cluster_shell::cluster;
pub mod cluster_harness;
pub use molten_preserves_shell as codec;
#[path = "collaborationscope/mod.rs"]
pub mod collaboration_scope;
pub use molten_compute_capacity as compute_capacity;
pub use molten_profile_config_core::config_portability_core;
pub mod content_replication;
pub mod content_store_adapter;
pub use molten_profile_config_core::context_profile_core;
#[path = "protocol/session.rs"]
pub mod conversation;
pub use molten_coordination_delivery as coordination_delivery;

impl molten_coordination_delivery::AdmittedManifestRef for crate::system_extension::AdmittedManifest {
    fn manifest(&self) -> &molten_core::system_extension::AdmittedSystemExtensionManifest {
        Self::manifest(self)
    }

    fn manifest_ref(&self) -> &str {
        Self::manifest_ref(self)
    }

    fn required_port_binding_refs(&self) -> std::collections::BTreeSet<&str> {
        self.required_port_bindings().iter().map(|binding| binding.binding_ref.as_str()).collect()
    }
}

#[path = "node/identity.rs"]
pub mod credential;
#[path = "retention/mod.rs"]
pub mod custody;
#[path = "node/daemon.rs"]
pub mod daemon_core;
pub use molten_authority_shell as delegation;
pub use molten_dag_sync as dag_sync;
pub use molten_dedupe as dedupe;
pub mod descriptor;
pub use molten_distributed_multinode_core::distributed_core;
pub use molten_evidence_cluster_shell::drift_core;
pub mod edgeway;
pub use molten_profile_config_core::effective_config_core;
pub mod engine;
#[cfg(feature = "executable-extents")]
pub use molten_executable_extent as executable_extent;
pub mod extension;
pub use molten_transport_fabric::fabric;
pub mod fabric_consistency;
pub use molten_fabric_crypto_identity as fabric_crypto_identity;
pub mod fabric_durability;
pub use molten_fabric_execution as fabric_execution;
pub mod fabric_membership;
pub mod fabric_observability;
pub mod fabric_simulation;
pub mod fabric_time;
pub mod fabric_transport;
pub mod failures;
pub use molten_service_hardening_shell::hardening_core;
pub mod inventory;
pub mod inventory_api;
#[path = "ledger/mod.rs"]
pub mod journal;
#[path = "node/runtime.rs"]
pub mod kernel;
pub use molten_launch_peering::launch;
#[path = "evidence/chain.rs"]
pub mod lineage;
pub use molten_evidence_cluster_shell::live_binding_adoption;
pub use molten_runtime_policy_shell::lineage_meta;
pub mod live_reliability;
pub use molten_local_materialization::local_store;
#[path = "nixos/vm.rs"]
pub mod machine;
pub use molten_local_materialization::materialization;
pub mod memo;
#[path = "federation/mod.rs"]
pub mod mesh;
#[path = "remote/dataspace.rs"]
pub mod meshspace;
#[path = "upgrades/mod.rs"]
pub mod migrations;
pub use molten_distributed_multinode_core::multinode_core;
pub mod narratives;
#[path = "node/nativesystemextension.rs"]
pub mod nativehostnode;
#[path = "iroh/exchange.rs"]
pub mod netlink;
pub use molten_protocol_cluster_core::node_service_fsm_core;
pub use molten_runtime_policy_shell::node_profile_config_core;
#[path = "node/servicehost/mod.rs"]
pub mod node_service_host;
#[path = "node/servicehosting/mod.rs"]
pub mod node_service_hosting;
pub mod node_state;
pub mod objects;
#[path = "coordination/mod.rs"]
pub mod orchestration;
pub use molten_launch_peering::peering;
pub use molten_phases_shell::phases;
#[path = "operator/dogfood.rs"]
pub mod pilot;
pub use molten_profile_config_core::pilot_readiness;
pub mod playback;
pub use molten_evidence_cluster_shell::proofs;
pub use molten_octet as octet;
pub use molten_phases_shell::proof_trace_core;
pub use molten_profile_config_core::profiling;
pub use molten_prolly_map as prolly_map;
pub use molten_protocol_cluster_core::propagation_core;
pub mod quality;
pub use molten_profile_config_core::release_profile_core;
pub use molten_protocol_cluster_core::raft_membership_core;
pub use molten_protocol_cluster_core::sans_io_protocol_core;
pub use molten_protocol_cluster_core::schema_identity_core_pilot;
pub use molten_runtime_policy_shell::quorum;
pub use molten_runtime_policy_shell::remediator;
pub use molten_runtime_support::supplies;
pub use molten_service_hardening_shell::registry;
#[cfg(feature = "spacewasm-pilot")]
pub use molten_spacewasm as spacewasm;
pub mod system_extension;
#[path = "harness/mod.rs"]
pub mod testbed;
pub use molten_evidence_cluster_shell::trace_core;
#[path = "rewrites/mod.rs"]
pub mod transforms;
pub use molten_transport_fabric::transport;
pub mod vault;
pub use molten_vault_shell as vault_authority;
pub mod wasm_component;
#[path = "wasm/performance/mod.rs"]
pub mod wasm_performance;
pub use molten_runtime_policy_shell::watchdog;
pub use molten_service_hardening_shell::worker_core;
#[path = "job/dag.rs"]
pub mod workload;
pub use molten_world_commit_merge::world_commit;
pub use molten_world_ops::world_branch_authority;
pub use molten_world_verification::world_benchmark;
pub mod world_distribution;
pub use molten_world_commit_merge::world_merge;
pub use molten_world_head as world_head;
pub use molten_world_ops::world_operator;
pub use molten_world_promotion as world_promotion;
pub use molten_world_verification::world_faults;
pub mod world_replay;
pub use molten_evidence_proof_core::mantle_coord;
pub use molten_evidence_proof_core::rising_tide;
#[cfg(feature = "doltlite-oracle")]
pub use molten_world_ops::world_state_oracle;
pub use molten_world_snapshot as world_snapshot;
pub use molten_world_witness as world_witness;

#[cfg(test)]
#[path = "lineage_meta/tests/evaluation.rs"]
mod lineage_meta_tests;
#[cfg(test)]
#[path = "node_profile_config_core/tests.rs"]
mod node_profile_config_core_tests;
#[cfg(test)]
mod quorum_tests;
#[cfg(test)]
#[path = "service/records_tests.rs"]
mod registry_tests;
#[cfg(test)]
mod remediator_tests;
#[cfg(test)]
#[path = "test/support.rs"]
pub(crate) mod test_support;
#[cfg(test)]
mod watchdog_tests;
// Loopback port claims for the library's tests: Linux abstract Unix sockets and the kernel's
// ephemeral range. Mounted here, not in `test_support`, which the integration test crates share.
#[cfg(all(test, target_os = "linux"))]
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
