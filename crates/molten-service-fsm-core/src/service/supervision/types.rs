//! The supervision suite, owned-state, run, replay and gate records.

use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::service_records::*;

/// The authority, resource, revocation, retention, lifecycle and effect-log evidence a suite
/// carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceSupervisionEvidenceInput {
    pub authority_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub revocation_refs: Vec<String>,
    pub retention_policy_refs: Vec<String>,
    pub prior_lifecycle_refs: Vec<String>,
    pub effect_log_refs: Vec<String>,
}

/// The fields of a `<service-owned-state-v1 ...>` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceOwnedStateInput {
    pub service_id: String,
    pub manifest_ref: Option<String>,
    pub owned_assertion_refs: Vec<String>,
    pub observer_refs: Vec<String>,
    pub live_ref_refs: Vec<String>,
    pub exposed_ref_refs: Vec<String>,
    pub pending_effect_refs: Vec<String>,
    pub foreign_ref_claims: Vec<String>,
}

/// A parsed `<service-owned-state-v1 ...>` record and its identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceOwnedState {
    pub state_ref: String,
    pub service_id: String,
    pub manifest_ref: Option<String>,
    pub owned_assertion_refs: Vec<String>,
    pub observer_refs: Vec<String>,
    pub live_ref_refs: Vec<String>,
    pub exposed_ref_refs: Vec<String>,
    pub pending_effect_refs: Vec<String>,
    pub foreign_ref_claims: Vec<String>,
    pub value: PackedValue,
}

/// The records a `<service-supervision-suite-v1 ...>` value binds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceSupervisionSuiteInput {
    pub manifest: PackedValue,
    pub links: Vec<PackedValue>,
    pub monitors: Vec<PackedValue>,
    pub restart_policy: PackedValue,
    pub owned_state: PackedValue,
    pub restart_attempt: u64,
    pub logical_step: u64,
    pub evidence: ServiceSupervisionEvidenceInput,
}

/// A parsed supervision suite and its identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceSupervisionSuite {
    pub suite_ref: String,
    pub manifest: ServiceManifest,
    pub links: Vec<ServiceLink>,
    pub monitors: Vec<ServiceMonitor>,
    pub restart_policy: ServiceRestartPolicy,
    pub owned_state: ServiceOwnedState,
    pub restart_attempt: u64,
    pub logical_step: u64,
    pub evidence: ServiceSupervisionEvidenceInput,
    pub value: PackedValue,
}

/// A supervision run: the suite, every record it produced and the report binding them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceSupervisionRun {
    pub suite_ref: String,
    pub suite_value: PackedValue,
    pub report_ref: String,
    pub failure_markers: Vec<PackedValue>,
    pub statuses: Vec<PackedValue>,
    pub lifecycle_receipts: Vec<PackedValue>,
    pub monitor_notifications: Vec<PackedValue>,
    pub restart_decisions: Vec<PackedValue>,
    pub scheduled_demands: Vec<PackedValue>,
    pub cleanup_receipts: Vec<PackedValue>,
    pub retractions: Vec<PackedValue>,
    pub retention_inputs: Vec<PackedValue>,
    pub value: PackedValue,
}

/// The outcome of re-running a report's suite and comparing report identities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceSupervisionReplay {
    pub expected_report_ref: String,
    pub actual_report_ref: String,
    pub decision: String,
}

/// A supervision gate decision and its receipt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceSupervisionGate {
    pub receipt_ref: String,
    pub report_ref: String,
    pub suite_ref: String,
    pub decision: String,
    pub restart_decision: Option<String>,
    pub status_count: usize,
    pub monitor_count: usize,
    pub cleanup_count: usize,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

/// A parsed `<service-supervision-gate-receipt-v1 ...>` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceSupervisionGateReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub report_ref: String,
    pub suite_ref: String,
    pub restart_decision: Option<String>,
    pub status_count: u64,
    pub monitor_count: u64,
    pub cleanup_count: u64,
    pub diagnostics: Vec<String>,
}

/// The record sequences a `<service-supervision-report-v1 ...>` value binds, in report order.
#[derive(Debug, Clone, Copy)]
pub struct ReportValueInput<'a> {
    pub suite_value: &'a PackedValue,
    pub failure_markers: &'a [PackedValue],
    pub statuses: &'a [PackedValue],
    pub lifecycle_receipts: &'a [PackedValue],
    pub monitor_notifications: &'a [PackedValue],
    pub restart_decisions: &'a [PackedValue],
    pub scheduled_demands: &'a [PackedValue],
    pub cleanup_receipts: &'a [PackedValue],
    pub retractions: &'a [PackedValue],
    pub retention_inputs: &'a [PackedValue],
}

#[derive(Debug, Clone, Copy)]
pub(super) struct GateReceiptValueInput<'a> {
    pub(super) decision: &'a str,
    pub(super) report_ref: &'a str,
    pub(super) suite_ref: &'a str,
    pub(super) restart_decision: Option<&'a str>,
    pub(super) status_count: usize,
    pub(super) monitor_count: usize,
    pub(super) cleanup_count: usize,
    pub(super) diagnostics: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RestartEvaluation {
    pub(super) decision: String,
    pub(super) attempt: u64,
    pub(super) backoff_slot: u64,
    pub(super) diagnostics: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct CleanupEvaluation {
    pub(super) cleanup_receipt: Option<PackedValue>,
    pub(super) retractions: Vec<PackedValue>,
    pub(super) retention_input: Option<PackedValue>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct CleanupTarget {
    pub(super) kind: String,
    pub(super) target_ref: String,
}
