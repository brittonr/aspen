//! Re-exported workspace crate modules forming `molten`'s public facade.

mod authority_exports {
    pub mod actions {
        pub use molten_actions::*;
    }
    pub use molten_runtime_support::ast_grep_runtime_authority_core;
    pub mod capabilities_core {
        pub use molten_capabilities_shell::*;
    }
    pub use molten_evidence_cluster_shell::cluster;
    pub use molten_runtime_support::burnin;
    pub mod codec {
        pub use molten_preserves_shell::*;
    }
    pub mod compute_capacity {
        pub use molten_compute_capacity::*;
    }
    pub use molten_profile_config_core::config_portability_core;
    pub use molten_profile_config_core::context_profile_core;
    pub mod coordination_delivery {
        pub use molten_coordination_delivery::*;
    }
    pub mod delegation {
        pub use molten_authority_shell::*;
    }
}

mod storage_exports {
    pub mod dag_sync {
        pub use molten_dag_sync::*;
    }
    pub mod dedupe {
        pub use molten_dedupe::*;
    }
    pub use molten_distributed_multinode_core::distributed_core;
    pub use molten_evidence_cluster_shell::drift_core;
    pub use molten_profile_config_core::effective_config_core;
    #[cfg(feature = "executable-extents")]
    pub mod executable_extent {
        pub use molten_executable_extent::*;
    }
    pub use molten_transport_fabric::fabric;
    pub mod fabric_crypto_identity {
        pub use molten_fabric_crypto_identity::*;
    }
    pub mod fabric_execution {
        pub use molten_fabric_execution::*;
    }
    pub use molten_launch_peering::launch;
    pub use molten_service_hardening_shell::hardening_core;
}

mod cluster_exports {
    pub use molten_distributed_multinode_core::multinode_core;
    pub use molten_evidence_cluster_shell::live_binding_adoption;
    pub use molten_evidence_cluster_shell::proofs;
    pub use molten_launch_peering::peering;
    pub use molten_local_materialization::local_store;
    pub use molten_local_materialization::materialization;
    pub use molten_phases_shell::phases;
    pub use molten_profile_config_core::pilot_readiness;
    pub use molten_protocol_cluster_core::node_service_fsm_core;
    pub use molten_runtime_policy_shell::lineage_meta;
    pub use molten_runtime_policy_shell::node_profile_config_core;
}

mod policy_exports {
    pub mod octet {
        pub use molten_octet::*;
    }
    pub use molten_phases_shell::proof_trace_core;
    pub use molten_profile_config_core::profiling;
    pub mod prolly_map {
        pub use molten_prolly_map::*;
    }
    pub use molten_profile_config_core::release_profile_core;
    pub use molten_protocol_cluster_core::propagation_core;
    pub use molten_protocol_cluster_core::raft_membership_core;
    pub use molten_protocol_cluster_core::sans_io_protocol_core;
    pub use molten_protocol_cluster_core::schema_identity_core_pilot;
    pub use molten_runtime_policy_shell::quorum;
    pub use molten_runtime_policy_shell::remediator;
    pub use molten_runtime_support::supplies;
}

mod runtime_exports {
    pub use molten_service_hardening_shell::registry;
    #[cfg(feature = "spacewasm-pilot")]
    pub mod spacewasm {
        pub use molten_spacewasm::*;
    }
    pub use molten_evidence_cluster_shell::trace_core;
    pub use molten_transport_fabric::transport;
    pub mod vault_authority {
        pub use molten_vault_shell::*;
    }
    pub use molten_runtime_policy_shell::watchdog;
    pub use molten_service_hardening_shell::worker_core;
    pub use molten_world_commit_merge::world_commit;
    pub use molten_world_commit_merge::world_merge;
    pub use molten_world_ops::world_branch_authority;
    pub use molten_world_verification::world_benchmark;
}

mod world_exports {
    pub mod world_head {
        pub use molten_world_head::*;
    }
    pub use molten_world_ops::world_operator;
    pub mod world_promotion {
        pub use molten_world_promotion::*;
    }
    pub use molten_evidence_proof_core::mantle_coord;
    pub use molten_evidence_proof_core::rising_tide;
    #[cfg(feature = "doltlite-oracle")]
    pub use molten_world_ops::world_state_oracle;
    pub use molten_world_verification::world_faults;
    pub mod world_snapshot {
        pub use molten_world_snapshot::*;
    }
    pub mod world_witness {
        pub use molten_world_witness::*;
    }
    pub mod core_api {
        pub use molten_core::*;
    }
}

pub use self::authority_exports::*;
pub use self::cluster_exports::*;
pub use self::policy_exports::*;
pub use self::runtime_exports::*;
pub use self::storage_exports::*;
pub use self::world_exports::*;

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
