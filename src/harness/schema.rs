//! Harness suite, report, gate, preflight, receipt, and repro-bundle schemas.
//!
//! Each child module owns one responsibility; directories group them by area. Siblings reach each
//! other through `super::<module>::<item>`, and other harness modules use only the re-exports
//! below.

// Data model, suite intake, and shared Preserves field decoding.
#[path = "schema/checks/mod.rs"]
mod audit;
#[path = "schema/repro/mod.rs"]
mod bundles;
mod executors;
#[path = "schema/redaction/mod.rs"]
mod filters;
mod gates;
mod grants;
mod model;
mod receipts;
mod trace;
#[path = "schema/preflight/mod.rs"]
mod vetting;

// Step, event, hostcall, report, and effect-log values.

// Budget and admission-policy gates with their Nickel and Basalt preflight evidence.

// Capability gate, authority contract, and UCAN proofset evidence.

// Report evidence validation: admission, actor registry, runtime predicates, boundaries,
// executions.

// Coverage, golden-trace, upgrade-replay, run, and multipeer receipts.

// Repro bundle construction and parsing.

// Redaction traversal, export profiles, gates, and transform receipts.

// Actor registry and executor preflight evidence.

// Executor configuration checks, Wasm inspection, and per-kind preflight validation.
mod model_gates_facade {
    mod grants_exports {
        pub use super::super::grants::capabilities_value;
        pub use super::super::grants::capability_gate_value;
        pub use super::super::grants::parse_capabilities;
        pub use super::super::grants::parse_capability_gate;
        pub use super::super::grants::proofs::admission_authority_evidence;
        pub use super::super::grants::validate_capability_gate_evidence;
    }

    mod model_core_exports {
        pub use super::super::model::ActorDecl;
        pub use super::super::model::ActorExecutorConfig;
        pub use super::super::model::ActorKind;
        pub use super::super::model::AdapterExecutorConfig;
        pub use super::super::model::Budget;
        pub use super::super::model::BudgetEvidence;
        pub use super::super::model::BudgetUsage;
        pub use super::super::model::Failure;
        pub use super::super::model::RemoteProxyExecutorConfig;
        pub use super::super::model::Report;
        pub use super::super::model::ReproBundle;
    }

    mod model_extra_exports {
        pub use super::super::model::ReproBundleKind;
        pub use super::super::model::ReproExportProfile;
        pub use super::super::model::SteelExecutorConfig;
        pub use super::super::model::Suite;
        pub use super::super::model::WasmExecutorConfig;
        pub use super::super::model::intake::parse_suite;
        pub use super::super::model::intake::suite_ref;
        pub use super::super::model::observed::CapabilityGateEvidence;
        pub use super::super::model::observed::EffectLogEntry;
        pub use super::super::model::observed::EventBoundary;
        pub use super::super::model::observed::HostcallEvidenceContext;
        pub use super::super::model::observed::Observation;
    }

    mod audit_exports {
        pub use super::super::audit::cast::actor_ids_for_step;
        pub use super::super::audit::cast::validate_actor_registry_evidence;
        pub use super::super::audit::crossing::validate_hostcall_evidence;
        pub use super::super::audit::trellis::validate_runtime_predicate_evidence;
        pub use super::super::audit::vetting::parse_admission_decision_event;
        pub use super::super::audit::vetting::validate_admission_evidence;
        pub use super::super::executors::introspect::wasm_executor_export_name;
        pub use super::super::executors::introspect::wasm_module_bytes;
        pub use super::super::executors::introspect::wasm_module_ref;
        pub use super::super::executors::sources::steel_source_ref;
    }

    mod gates_exports {
        pub use super::super::gates::allowance::budget_limits_value;
        pub use super::super::gates::allowance::budget_value;
        pub use super::super::gates::allowance::parse_budget;
        pub use super::super::gates::rules::parse_policy;
        pub use super::super::gates::rules::parse_policy_gate;
        pub use super::super::gates::rules::policy_gate_value;
        pub use super::super::gates::rules::policy_value;
        pub use super::super::gates::rules::validate_policy_gate_evidence;
        pub use super::super::gates::spend::budget_gate_value;
        pub use super::super::gates::spend::parse_budget_gate;
        pub use super::super::gates::spend::validate_budget_fixture_evidence;
        pub use super::super::gates::spend::validate_budget_gate_evidence;
    }

    pub use self::audit_exports::*;
    pub use self::gates_exports::*;
    pub use self::grants_exports::*;
    pub use self::model_core_exports::*;
    pub use self::model_extra_exports::*;
}

mod trace_receipts_facade {
    mod bundles_exports {
        pub use super::super::bundles::bundling::failure_repro_bundle_value;
        pub use super::super::bundles::bundling::failure_repro_bundle_value_with_command;
        pub use super::super::bundles::bundling::profiled_repro_bundle_value_with_command;
        pub use super::super::bundles::bundling::repro_bundle_value;
        pub use super::super::bundles::bundling::repro_bundle_value_with_command;
        pub use super::super::bundles::bundling::sealed_repro_bundle_value_with_command_and_receipt;
        pub use super::super::bundles::unpack::parse_repro_bundle;
        pub use super::super::bundles::unpack::repro_bundle_report_value;
        pub use super::super::bundles::unpack::repro_bundle_summary;
    }

    mod receipts_exports {
        pub use super::super::receipts::attestation::deterministic_multipeer_receipt_value;
        pub use super::super::receipts::attestation::run_receipt_value;
        pub use super::super::receipts::attestation::validate_deterministic_multipeer_receipt;
        pub use super::super::receipts::attestation::validate_harness_run_receipt;
        pub use super::super::receipts::blessing::GoldenTraceUpdateInput;
        pub use super::super::receipts::blessing::golden_trace_update_receipt_value;
        pub use super::super::receipts::blessing::validate_golden_trace_update_receipt;
        pub use super::super::receipts::migration::upgrade_replay_receipt_value;
        pub use super::super::receipts::migration::validate_upgrade_replay_receipt;
        pub use super::super::receipts::tally::boundary_coverage_value;
    }

    mod trace_events_exports {
        pub use super::super::trace::calls::actor_input_value;
        pub use super::super::trace::calls::actor_output_value;
        pub use super::super::trace::calls::hostcall_decision_value;
        pub use super::super::trace::calls::hostcall_request_value;
        pub use super::super::trace::calls::validate_hostcall_effect_binding_request;
        pub use super::super::trace::events::ObservationValueInput;
        pub use super::super::trace::events::admission_decision_event_value_with_authority;
        pub use super::super::trace::events::event_value;
        pub use super::super::trace::events::observation_value;
        pub use super::super::trace::events::snapshot_value;
        pub use super::super::trace::events::step_value;
    }

    mod trace_outcome_exports {
        pub use super::super::trace::outcome::ReportValueInput;
        pub use super::super::trace::outcome::failure_summary;
        pub use super::super::trace::outcome::failure_value;
        pub use super::super::trace::outcome::parse_failure;
        pub use super::super::trace::outcome::report_failure_value;
        pub use super::super::trace::outcome::report_value;
        pub use super::super::trace::outcome::suite_failure_value;
        pub use super::super::trace::reading::parse_report;
        pub use super::super::trace::reading::report_suite_value;
    }

    mod trace_runs_exports {
        pub use super::super::trace::runs::SteelExecutionReceiptInput;
        pub use super::super::trace::runs::SteelResourceReceiptInput;
        pub use super::super::trace::runs::WasmAbiReceiptInput;
        pub use super::super::trace::runs::WasmExecutionReceiptInput;
        pub use super::super::trace::runs::steel_execution_receipt_value;
        pub use super::super::trace::runs::wasm_execution_receipt_value;
        pub use super::super::trace::tape::append_effect_entries_from_events;
        pub use super::super::trace::tape::effect_log_from_observations;
        #[cfg(test)]
        pub use super::super::trace::tape::effect_log_value;
        pub use super::super::trace::tape::effect_request_sequence;
        pub use super::super::trace::tape::effect_response_sequence_and_value;
        pub use super::super::trace::tape::event_boundary;
    }

    mod vetting_exports {
        pub use super::super::vetting::clearance::parse_executor_preflights;
        pub use super::super::vetting::crosscheck::validate_executor_preflight_evidence;
        pub use super::super::vetting::readiness::executor_preflights_value;
        pub use super::super::vetting::readiness::validate_executor_preflight_inputs;
        pub use super::super::vetting::roster::actor_registry_value;
        pub use super::super::vetting::roster::parse_actor_registry;
    }

    pub use self::bundles_exports::*;
    pub use self::receipts_exports::*;
    pub use self::trace_events_exports::*;
    pub use self::trace_outcome_exports::*;
    pub use self::trace_runs_exports::*;
    pub use self::vetting_exports::*;
}

pub use self::model_gates_facade::*;
pub use self::trace_receipts_facade::*;
