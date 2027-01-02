#![register_tool(octet)]
#![feature(register_tool)]
#![cfg_attr(not(test), forbid(unsafe_code))]

#[cfg(test)]
extern crate alloc;

mod bounded;
mod exports;
#[path = "node/daemon.rs"]
mod hostd;

#[path = "chunk/store.rs"]
pub mod blocks;
pub mod content_store_adapter;
pub mod fabric_consistency;
pub mod live_reliability;
#[path = "federation/mod.rs"]
pub mod mesh;
pub mod narratives;
#[path = "node/servicehosting/mod.rs"]
pub mod node_service_hosting;

#[path = "."]
mod grp_a {
    pub mod addressable_actor;
    pub mod capability_qualification;
    pub mod cells;
    pub mod cluster_harness;
    #[path = "collaborationscope/mod.rs"]
    pub mod collaboration_scope;
    pub mod content_replication;
    #[path = "protocol/session.rs"]
    pub mod conversation;
    #[path = "node/identity.rs"]
    pub mod credential;
    #[path = "retention/mod.rs"]
    pub mod custody;
    pub mod daemon_core {
        pub use crate::hostd::*;
    }
    pub mod descriptor;
    pub mod edgeway;
}

#[path = "."]
mod grp_b {
    pub mod engine;
    pub mod extension;
    #[path = "fabric/durability.rs"]
    pub mod fabric_durability;
    #[path = "fabric/membership.rs"]
    pub mod fabric_membership;
    pub mod fabric_observability;
    pub mod fabric_simulation;
    #[path = "fabric/time.rs"]
    pub mod fabric_time;
    #[path = "fabric/transport.rs"]
    pub mod fabric_transport;
    pub mod failures;
    pub mod inventory;
    pub mod inventory_api;
    #[path = "ledger/mod.rs"]
    pub mod journal;
}

#[path = "."]
mod grp_c {
    #[path = "node/runtime.rs"]
    pub mod kernel;
    #[path = "evidence/chain.rs"]
    pub mod lineage;
    #[path = "nixos/vm.rs"]
    pub mod machine;
    pub mod memo;
    #[path = "remote/dataspace.rs"]
    pub mod meshspace;
    #[path = "upgrades/mod.rs"]
    pub mod migrations;
    #[path = "node/nativesystemextension.rs"]
    pub mod nativehostnode;
    #[path = "iroh/exchange.rs"]
    pub mod netlink;
    #[path = "node/servicehost/mod.rs"]
    pub mod node_service_host;
    pub mod node_state;
    pub mod objects;
    #[path = "coordination/mod.rs"]
    pub mod orchestration;
}

#[path = "."]
mod grp_d {
    #[path = "capsule/mod.rs"]
    mod capsule;
    #[path = "operator/dogfood.rs"]
    pub mod pilot;
    pub mod playback;
    pub mod quality;
    pub mod system_extension;
    #[path = "harness/mod.rs"]
    pub mod testbed;
    #[path = "rewrites/mod.rs"]
    pub mod transforms;
    pub mod vault;
    pub mod wasm_component;
    #[path = "wasm/performance/mod.rs"]
    pub mod wasm_performance;
    #[path = "job/dag.rs"]
    pub mod workload;
    pub mod world_distribution;
    pub mod world_replay {
        pub use super::capsule::*;
    }
}

pub use self::exports::*;
pub use self::grp_a::*;
pub use self::grp_b::*;
pub use self::grp_c::*;
pub use self::grp_d::*;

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

#[cfg(test)]
#[path = "lineage_meta/tests/evaluation.rs"]
mod lineage_meta_tests;
#[cfg(test)]
#[path = "node_profile_config_core/tests.rs"]
mod node_profile_config_core_tests;
#[cfg(test)]
#[path = "suite/quorum.rs"]
mod quorum_tests;
#[cfg(test)]
#[path = "service/records.rs"]
mod registry_tests;
#[cfg(test)]
#[path = "suite/remediator.rs"]
mod remediator_tests;
#[cfg(test)]
#[path = "test/support.rs"]
pub(crate) mod test_support;
#[cfg(test)]
#[path = "suite/watchdog.rs"]
mod watchdog_tests;
// Loopback port claims for the library's tests: Linux abstract Unix sockets and the kernel's
// ephemeral range. Mounted here, not in `test_support`, which the integration test crates share.
#[cfg(all(test, target_os = "linux"))]
pub(crate) mod test_loopback;

#[cfg(test)]
mod tests {
    #[test]
    fn greeting_mentions_project_name() {
        assert!(super::greeting().contains("molten"));
    }
}
