//! Harness suite, report, gate, preflight, receipt, and repro-bundle schemas.
//!
//! Each child module owns one responsibility; directories group them by area. Siblings reach each
//! other through `super::<module>::<item>`, and other harness modules use only the re-exports
//! below.

// Data model, suite intake, and shared Preserves field decoding.
mod checks;
mod executors;
mod gates;
mod grants;
mod model;
mod preflight;
mod receipts;
mod redaction;
mod repro;
mod trace;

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
pub use grants::capabilities_value;
pub use grants::capability_gate_value;
pub use grants::parse_capabilities;
pub use grants::parse_capability_gate;
pub use grants::validate_capability_gate_evidence;
pub use model::ActorDecl;
pub use model::ActorExecutorConfig;
pub use model::ActorKind;
pub use model::AdapterExecutorConfig;
pub use model::Budget;
pub use model::BudgetEvidence;
pub use model::BudgetUsage;
pub use model::Failure;
pub use model::RemoteProxyExecutorConfig;
pub use model::Report;
pub use model::ReproBundle;
pub use model::ReproBundleKind;
pub use model::ReproExportProfile;
pub use model::SteelExecutorConfig;
pub use model::Suite;
pub use model::WasmExecutorConfig;

pub use self::checks::cast::actor_ids_for_step;
pub use self::checks::cast::validate_actor_registry_evidence;
pub use self::checks::crossing::validate_hostcall_evidence;
pub use self::checks::trellis::validate_runtime_predicate_evidence;
pub use self::checks::vetting::parse_admission_decision_event;
pub use self::checks::vetting::validate_admission_evidence;
pub use self::executors::introspect::wasm_executor_export_name;
pub use self::executors::introspect::wasm_module_bytes;
pub use self::executors::introspect::wasm_module_ref;
pub use self::executors::sources::steel_source_ref;
pub use self::gates::allowance::budget_limits_value;
pub use self::gates::allowance::budget_value;
pub use self::gates::allowance::parse_budget;
pub use self::gates::rules::parse_policy;
pub use self::gates::rules::parse_policy_gate;
pub use self::gates::rules::policy_gate_value;
pub use self::gates::rules::policy_value;
pub use self::gates::rules::validate_policy_gate_evidence;
pub use self::gates::spend::budget_gate_value;
pub use self::gates::spend::parse_budget_gate;
pub use self::gates::spend::validate_budget_fixture_evidence;
pub use self::gates::spend::validate_budget_gate_evidence;
pub use self::grants::proofs::admission_authority_evidence;
pub use self::model::intake::parse_suite;
pub use self::model::intake::suite_ref;
pub use self::model::observed::CapabilityGateEvidence;
pub use self::model::observed::EffectLogEntry;
pub use self::model::observed::EventBoundary;
pub use self::model::observed::HostcallEvidenceContext;
pub use self::model::observed::Observation;
pub use self::preflight::clearance::parse_executor_preflights;
pub use self::preflight::crosscheck::validate_executor_preflight_evidence;
pub use self::preflight::readiness::executor_preflights_value;
pub use self::preflight::readiness::validate_executor_preflight_inputs;
pub use self::preflight::roster::actor_registry_value;
pub use self::preflight::roster::parse_actor_registry;
pub use self::receipts::attestation::deterministic_multipeer_receipt_value;
pub use self::receipts::attestation::run_receipt_value;
pub use self::receipts::attestation::validate_deterministic_multipeer_receipt;
pub use self::receipts::attestation::validate_harness_run_receipt;
pub use self::receipts::blessing::golden_trace_update_receipt_value;
pub use self::receipts::blessing::validate_golden_trace_update_receipt;
pub use self::receipts::migration::upgrade_replay_receipt_value;
pub use self::receipts::migration::validate_upgrade_replay_receipt;
pub use self::receipts::tally::boundary_coverage_value;
pub use self::repro::bundling::failure_repro_bundle_value;
pub use self::repro::bundling::failure_repro_bundle_value_with_command;
pub use self::repro::bundling::profiled_repro_bundle_value_with_command;
pub use self::repro::bundling::repro_bundle_value;
pub use self::repro::bundling::repro_bundle_value_with_command;
pub use self::repro::bundling::sealed_repro_bundle_value_with_command_and_receipt;
pub use self::repro::unpack::parse_repro_bundle;
pub use self::repro::unpack::repro_bundle_report_value;
pub use self::repro::unpack::repro_bundle_summary;
pub use self::trace::calls::actor_input_value;
pub use self::trace::calls::actor_output_value;
pub use self::trace::calls::hostcall_decision_value;
pub use self::trace::calls::hostcall_request_value;
pub use self::trace::calls::validate_hostcall_effect_binding_request;
pub use self::trace::events::admission_decision_event_value_with_authority;
pub use self::trace::events::event_value;
pub use self::trace::events::observation_value;
pub use self::trace::events::snapshot_value;
pub use self::trace::events::step_value;
pub use self::trace::outcome::ReportValueInput;
pub use self::trace::outcome::failure_summary;
pub use self::trace::outcome::failure_value;
pub use self::trace::outcome::parse_failure;
pub use self::trace::outcome::report_failure_value;
pub use self::trace::outcome::report_value;
pub use self::trace::outcome::suite_failure_value;
pub use self::trace::reading::parse_report;
pub use self::trace::reading::report_suite_value;
pub use self::trace::runs::SteelExecutionReceiptInput;
pub use self::trace::runs::SteelResourceReceiptInput;
pub use self::trace::runs::WasmAbiReceiptInput;
pub use self::trace::runs::WasmExecutionReceiptInput;
pub use self::trace::runs::steel_execution_receipt_value;
pub use self::trace::runs::wasm_execution_receipt_value;
pub use self::trace::tape::append_effect_entries_from_events;
pub use self::trace::tape::effect_log_from_observations;
#[cfg(test)]
pub use self::trace::tape::effect_log_value;
pub use self::trace::tape::effect_request_sequence;
pub use self::trace::tape::effect_response_sequence_and_value;
pub use self::trace::tape::event_boundary;
