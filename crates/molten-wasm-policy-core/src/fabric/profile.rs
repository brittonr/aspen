//! Decoded profile model and validation entrypoints for `molten.wasm.component.fabric.v1`
//! and unchanged-inactive verification for `molten.wasm.component.effects.v1`.
// r[impl molten.wasm_component.admitted_fabric_effect_world]

mod checks;

pub use self::checks::validate_effects_v1_inactive;
pub use self::checks::validate_export;
pub use self::checks::validate_runtime;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaseResources {
    pub max_component_bytes: u64,
    pub max_wit_bytes: u64,
    pub max_table_elements: u64,
    pub max_instances: u64,
    pub max_memories: u64,
    pub max_tables: u64,
    pub max_stack_bytes: u64,
    pub max_result_bytes: u64,
    pub max_concurrency: u64,
    pub max_imports: u64,
    pub max_exports: u64,
    pub max_preserves_depth: u64,
    pub max_preserves_nodes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BudgetTierSpec {
    pub tier_id: alloc::string::String,
    pub fuel: u64,
    pub max_memory_bytes: u64,
    pub max_single_hostcall_bytes: u64,
    pub max_cumulative_hostcall_bytes: u64,
    pub max_hostcalls_per_turn: u32,
    pub epoch_deadline_ticks: u64,
    pub epoch_tick_interval_ms: u64,
    pub host_future_deadline_ms: u64,
    pub host_cleanup_deadline_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BudgetTiers {
    pub micro_callback: BudgetTierSpec,
    pub actor_turn: BudgetTierSpec,
    pub service_handler: BudgetTierSpec,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilitySpec {
    pub interface: alloc::string::String,
    pub wit_import: alloc::string::String,
    pub effect_id: alloc::string::String,
    pub ucan_ability: alloc::string::String,
    pub resource_prefix: alloc::string::String,
    pub is_effectful: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SafetyInvariants {
    pub independent_host_future_cancellation_owner: bool,
    pub reservation_persisted_before_effect: bool,
    pub outcome_persisted_before_replay: bool,
    pub poison_session_on_post_reservation_failure: bool,
    pub silent_retry_permitted: bool,
    pub offline_replay_live_adapters: u32,
    pub offline_replay_authority_grants: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Runtime {
    pub profile_id: alloc::string::String,
    pub execution_admitted: bool,
    pub evidence_scope: crate::component::model::EvidenceScope,
    pub runtime_strategy: alloc::string::String,
    pub toolchain: crate::component::model::ToolchainCohort,
    pub wit: crate::component::model::WitCohort,
    pub features: crate::component::model::FeatureCohort,
    pub determinism: crate::component::model::DeterminismProfile,
    pub base_resources: BaseResources,
    pub budget_tiers: BudgetTiers,
    pub allowed_imports: alloc::vec::Vec<alloc::string::String>,
    pub allowed_exports: alloc::vec::Vec<alloc::string::String>,
    pub allowed_wasi_interfaces: alloc::vec::Vec<alloc::string::String>,
    pub capability_matrix: alloc::vec::Vec<CapabilitySpec>,
    pub required_current_inputs: alloc::vec::Vec<alloc::string::String>,
    pub safety_invariants: SafetyInvariants,
    pub non_claims: alloc::vec::Vec<alloc::string::String>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Export {
    pub schema_id: alloc::string::String,
    pub schema_version: u32,
    pub source_language: alloc::string::String,
    pub profile: Runtime,
}

/// Minimal view of `config/wasm-component-runtime/generated/effect-contract.json` verifying
/// that `molten.wasm.component.effects.v1` remains contract-only (`execution_admitted = false`).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct EffectsV1Snapshot {
    pub profile_id: alloc::string::String,
    pub execution_admitted: bool,
    pub allowed_wasi_interfaces: alloc::vec::Vec<alloc::string::String>,
}
