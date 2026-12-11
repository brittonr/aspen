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
pub use allowance::budget_limits_value;
pub use allowance::budget_value;
pub use allowance::parse_budget;
pub use attestation::deterministic_multipeer_receipt_value;
pub use attestation::run_receipt_value;
pub use attestation::validate_deterministic_multipeer_receipt;
pub use attestation::validate_harness_run_receipt;
pub use blessing::golden_trace_update_receipt_value;
pub use blessing::validate_golden_trace_update_receipt;
pub use bundling::failure_repro_bundle_value;
pub use bundling::failure_repro_bundle_value_with_command;
pub use bundling::profiled_repro_bundle_value_with_command;
pub use bundling::repro_bundle_value;
pub use bundling::repro_bundle_value_with_command;
pub use bundling::sealed_repro_bundle_value_with_command_and_receipt;
pub use calls::actor_input_value;
pub use calls::actor_output_value;
pub use calls::hostcall_decision_value;
pub use calls::hostcall_request_value;
pub use calls::validate_hostcall_effect_binding_request;
pub use cast::actor_ids_for_step;
pub use cast::validate_actor_registry_evidence;
pub use clearance::parse_executor_preflights;
pub use crosscheck::validate_executor_preflight_evidence;
pub use crossing::validate_hostcall_evidence;
pub use events::admission_decision_event_value_with_authority;
pub use events::event_value;
pub use events::observation_value;
pub use events::snapshot_value;
pub use events::step_value;
pub use grants::capabilities_value;
pub use grants::capability_gate_value;
pub use grants::parse_capabilities;
pub use grants::parse_capability_gate;
pub use grants::validate_capability_gate_evidence;
pub use intake::parse_suite;
pub use intake::suite_ref;
pub use introspect::wasm_executor_export_name;
pub use introspect::wasm_module_bytes;
pub use introspect::wasm_module_ref;
pub use migration::upgrade_replay_receipt_value;
pub use migration::validate_upgrade_replay_receipt;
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
pub use observed::CapabilityGateEvidence;
pub use observed::EffectLogEntry;
pub use observed::EventBoundary;
pub use observed::HostcallEvidenceContext;
pub use observed::Observation;
pub use outcome::ReportValueInput;
pub use outcome::failure_summary;
pub use outcome::failure_value;
pub use outcome::parse_failure;
pub use outcome::report_failure_value;
pub use outcome::report_value;
pub use outcome::suite_failure_value;
pub use proofs::admission_authority_evidence;
pub use readiness::executor_preflights_value;
pub use readiness::validate_executor_preflight_inputs;
pub use reading::parse_report;
pub use reading::report_suite_value;
pub use roster::actor_registry_value;
pub use roster::parse_actor_registry;
pub use rules::parse_policy;
pub use rules::parse_policy_gate;
pub use rules::policy_gate_value;
pub use rules::policy_value;
pub use rules::validate_policy_gate_evidence;
pub use runs::SteelExecutionReceiptInput;
pub use runs::SteelResourceReceiptInput;
pub use runs::WasmAbiReceiptInput;
pub use runs::WasmExecutionReceiptInput;
pub use runs::steel_execution_receipt_value;
pub use runs::wasm_execution_receipt_value;
pub use sources::steel_source_ref;
pub use spend::budget_gate_value;
pub use spend::parse_budget_gate;
pub use spend::validate_budget_fixture_evidence;
pub use spend::validate_budget_gate_evidence;
pub use tally::boundary_coverage_value;
pub use tape::append_effect_entries_from_events;
pub use tape::effect_log_from_observations;
#[cfg(test)]
pub use tape::effect_log_value;
pub use tape::effect_request_sequence;
pub use tape::effect_response_sequence_and_value;
pub use tape::event_boundary;
pub use trellis::validate_runtime_predicate_evidence;
pub use unpack::parse_repro_bundle;
pub use unpack::repro_bundle_report_value;
pub use unpack::repro_bundle_summary;
pub use vetting::parse_admission_decision_event;
pub use vetting::validate_admission_evidence;

use self::checks::bytecode;
use self::checks::cast;
use self::checks::crossing;
use self::checks::scheme;
use self::checks::trellis;
use self::checks::vetting;
use self::executors::introspect;
use self::executors::sources;
use self::executors::variants;
use self::gates::allotment;
use self::gates::allowance;
use self::gates::covenant;
use self::gates::evaluator;
use self::gates::rules;
use self::gates::spend;
use self::grants::proofs;
use self::grants::warrant;
use self::model::decode;
use self::model::fields;
use self::model::intake;
use self::model::observed;
use self::preflight::clearance;
use self::preflight::crosscheck;
use self::preflight::readiness;
use self::preflight::roster;
use self::preflight::setup;
use self::receipts::attestation;
use self::receipts::blessing;
use self::receipts::migration;
use self::receipts::tally;
use self::redaction::audience;
use self::redaction::disclosure;
use self::redaction::ledgering;
use self::redaction::masking;
use self::redaction::scrub;
use self::repro::bundling;
use self::repro::manifest;
use self::repro::sealing;
use self::repro::tailored;
use self::repro::unpack;
use self::repro::unseal;
use self::trace::calls;
use self::trace::events;
use self::trace::handles;
use self::trace::outcome;
use self::trace::reading;
use self::trace::runs;
use self::trace::tape;
