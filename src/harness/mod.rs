#[path = "wasm/executor.rs"]
mod component;
pub mod composition;
#[path = "dynamic_evidence/mod.rs"]
mod runtimeproof;
pub mod dynamic_evidence {
    pub use super::runtimeproof::*;
}
#[path = "gate.rs"]
mod barrier;
#[path = "executor.rs"]
mod driver;
#[path = "steel/executor.rs"]
mod metal;
#[path = "core.rs"]
pub mod nucleus;
#[path = "replay.rs"]
mod rerun;
mod runner;
mod schema;

mod core {
    pub(crate) use super::nucleus::*;
}
mod steel_executor {
    pub(crate) use super::metal::*;
}
mod wasm_executor {
    pub(crate) use super::component::*;
}

pub type HarnessStep = nucleus::CoreStep;

mod barrier_facade {
    pub use super::barrier::Check;
    pub use super::barrier::Receipt;
    pub use super::barrier::check_summary;
    pub use super::barrier::check_value;
    pub use super::barrier::parse_receipt;
    pub use super::barrier::parse_repro_verify_receipt;
    pub use super::barrier::receipt_summary;
    pub use super::barrier::receipt_value;
    pub use super::barrier::repro_bundle_value_with_export_profile;
    pub use super::barrier::repro_verify_receipt_summary;
    pub use super::barrier::repro_verify_receipt_value;
    pub use super::barrier::sealed_repro_bundle_value_with_command;
}

mod runner_facade {
    pub use super::driver::ActorExecutorDecl;
    pub use super::driver::ActorExecutorKind;
    pub use super::driver::actor_executor_registry;
    pub use super::rerun::ReplayOutcome;
    pub use super::rerun::ReportValidation;
    pub use super::rerun::replay_report_value;
    pub use super::rerun::report_summary;
    pub use super::rerun::validate_report_value;
    pub use super::runner::HarnessRun;
    pub use super::runner::run_suite;
    pub use super::runner::run_suite_value;
}

mod schema_types_facade {
    pub use super::schema::ActorDecl;
    pub use super::schema::ActorExecutorConfig;
    pub use super::schema::ActorKind;
    pub use super::schema::AdapterExecutorConfig;
    pub use super::schema::Budget;
    pub use super::schema::CapabilityGateEvidence;
    pub use super::schema::Failure;
    pub use super::schema::RemoteProxyExecutorConfig;
    pub use super::schema::ReproBundle;
    pub use super::schema::ReproBundleKind;
}

mod schema_config_facade {
    pub use super::schema::ReproExportProfile;
    pub use super::schema::SteelExecutorConfig;
    pub use super::schema::Suite;
    pub use super::schema::WasmExecutorConfig;
    pub use super::schema::actor_registry_value;
    pub use super::schema::boundary_coverage_value;
    pub use super::schema::budget_gate_value;
    pub use super::schema::budget_limits_value;
    pub use super::schema::capabilities_value;
    pub use super::schema::capability_gate_value;
}

mod schema_values_facade {
    pub use super::schema::GoldenTraceUpdateInput;
    pub use super::schema::deterministic_multipeer_receipt_value;
    pub use super::schema::executor_preflights_value;
    pub use super::schema::failure_repro_bundle_value;
    pub use super::schema::failure_repro_bundle_value_with_command;
    pub use super::schema::failure_summary;
    pub use super::schema::failure_value;
    pub use super::schema::golden_trace_update_receipt_value;
    pub use super::schema::policy_gate_value;
    pub use super::schema::policy_value;
    pub use super::schema::report_failure_value;
}

mod schema_parse_facade {
    pub use super::schema::parse_budget_gate;
    pub use super::schema::parse_capabilities;
    pub use super::schema::parse_capability_gate;
    pub use super::schema::parse_executor_preflights;
    pub use super::schema::parse_failure;
    pub use super::schema::parse_policy;
    pub use super::schema::parse_policy_gate;
    pub use super::schema::parse_repro_bundle;
    pub use super::schema::parse_suite;
    pub use super::schema::report_suite_value;
    pub use super::schema::repro_bundle_report_value;
}

mod schema_receipts_facade {
    pub use super::schema::repro_bundle_summary;
    pub use super::schema::repro_bundle_value;
    pub use super::schema::repro_bundle_value_with_command;
    pub use super::schema::run_receipt_value;
    pub use super::schema::suite_failure_value;
    pub use super::schema::upgrade_replay_receipt_value;
    pub use super::schema::validate_deterministic_multipeer_receipt;
    pub use super::schema::validate_golden_trace_update_receipt;
    pub use super::schema::validate_harness_run_receipt;
    pub use super::schema::validate_upgrade_replay_receipt;
}

pub use self::barrier_facade::*;
pub use self::runner_facade::*;
pub use self::schema_config_facade::*;
pub use self::schema_parse_facade::*;
pub use self::schema_receipts_facade::*;
pub use self::schema_types_facade::*;
pub use self::schema_values_facade::*;

#[cfg(test)]
mod tests;
