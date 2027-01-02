//! Readers of the restart and receipt records, and the record classifier.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::super::checks::*;
use super::super::kinds::*;
use super::super::rules::*;
use super::decode::*;
use super::shape::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::wire::*;

pub fn parse_unit_restart_policy(value: &PackedValue) -> Result<UnitRestartPolicy> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = labelled_fields(value, "service-restart-policy-v1", 7)?;
    require_schema(&fields[0], SERVICE_RESTART_POLICY_SCHEMA, field("service restart policy schema"))?;
    let checks = parse_checks(&fields[6])?;
    require_check(&checks, "bounded-restart", field("service restart policy"))?;
    let policy = UnitRestartPolicy {
        policy_ref: canonical_hash(value),
        policy_id: record_string(&fields[1], "policy-id")?,
        max_attempts: record_u64(&fields[2], "max-attempts")?,
        window_steps: record_u64(&fields[3], "window-steps")?,
        backoff_steps: record_u64(&fields[4], "backoff-steps")?,
        resource_refs: parse_ref_sequence(&fields[5], "resource")?,
        value: value.clone(),
    };
    validate_restart_policy_parsed(&policy)?;
    Ok(policy)
}

pub fn parse_unit_restart_decision(value: &PackedValue) -> Result<UnitRestartDecision> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = labelled_fields(value, "service-restart-decision-v1", 14)?;
    require_schema(&fields[0], SERVICE_RESTART_DECISION_SCHEMA, field("service restart decision schema"))?;
    let checks = parse_checks(&fields[13])?;
    require_check(&checks, "bounded-restart", field("service restart decision"))?;
    let decision = UnitRestartDecision {
        decision_ref: canonical_hash(value),
        decision: record_string(&fields[1], "decision")?,
        service_id: record_string(&fields[2], "service-id")?,
        manifest_ref: record_optional_ref(&fields[3], "manifest")?,
        policy_ref: record_ref(&fields[4], "policy")?,
        attempt: record_u64(&fields[5], "attempt")?,
        max_attempts: record_u64(&fields[6], "max-attempts")?,
        window_step: record_u64(&fields[7], "window-step")?,
        backoff_slot: record_u64(&fields[8], "backoff-slot")?,
        prior_lifecycle_refs: parse_ref_sequence(&fields[9], "prior-lifecycle")?,
        authority_refs: parse_ref_sequence(&fields[10], "authority")?,
        resource_refs: parse_ref_sequence(&fields[11], "resource")?,
        diagnostics: parse_string_sequence(&fields[12], "diagnostics")?,
        value: value.clone(),
    };
    validate_restart_decision_parsed(&decision)?;
    debug_assert!(!decision.decision_ref.is_empty());
    debug_assert!(!decision.service_id.is_empty());
    Ok(decision)
}

pub fn parse_unit_lifecycle_receipt(value: &PackedValue) -> Result<UnitLifecycleReceipt> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = labelled_fields(value, "service-lifecycle-receipt-v1", 12)?;
    require_schema(&fields[0], SERVICE_LIFECYCLE_RECEIPT_SCHEMA, field("service lifecycle receipt schema"))?;
    let checks = parse_checks(&fields[11])?;
    require_check(&checks, "canonical-receipt", field("service lifecycle receipt"))?;
    let receipt = UnitLifecycleReceipt {
        receipt_ref: canonical_hash(value),
        operation: record_string(&fields[1], "operation")?,
        decision: record_string(&fields[2], "decision")?,
        service_id: record_string(&fields[3], "service-id")?,
        manifest_ref: record_optional_ref(&fields[4], "manifest")?,
        status_ref: record_optional_ref(&fields[5], "status")?,
        authority_refs: parse_ref_sequence(&fields[6], "authority")?,
        resource_refs: parse_ref_sequence(&fields[7], "resource")?,
        effect_profile_refs: parse_ref_sequence(&fields[8], "effect-profile")?,
        supervision_refs: parse_ref_sequence(&fields[9], "supervision")?,
        diagnostics: parse_string_sequence(&fields[10], "diagnostics")?,
        value: value.clone(),
    };
    validate_lifecycle_parsed(&receipt)?;
    debug_assert!(!receipt.receipt_ref.is_empty());
    debug_assert!(!receipt.service_id.is_empty());
    Ok(receipt)
}

pub fn parse_unit_cleanup_receipt(value: &PackedValue) -> Result<UnitCleanupReceipt> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = labelled_fields(value, "service-cleanup-receipt-v1", 15)?;
    require_schema(&fields[0], SERVICE_CLEANUP_RECEIPT_SCHEMA, field("service cleanup receipt schema"))?;
    let checks = parse_checks(&fields[14])?;
    require_check(&checks, "owned-state-only", field("service cleanup receipt"))?;
    let receipt = UnitCleanupReceipt {
        receipt_ref: canonical_hash(value),
        decision: record_string(&fields[1], "decision")?,
        service_id: record_string(&fields[2], "service-id")?,
        manifest_ref: record_optional_ref(&fields[3], "manifest")?,
        authority_refs: parse_ref_sequence(&fields[4], "authority")?,
        owned_assertion_refs: parse_ref_sequence(&fields[5], "owned-assertions")?,
        observer_refs: parse_ref_sequence(&fields[6], "observers")?,
        live_ref_refs: parse_ref_sequence(&fields[7], "live-refs")?,
        exposed_ref_refs: parse_ref_sequence(&fields[8], "exposed-refs")?,
        pending_effect_refs: parse_ref_sequence(&fields[9], "pending-effects")?,
        retraction_refs: parse_ref_sequence(&fields[10], "retractions")?,
        revocation_refs: parse_ref_sequence(&fields[11], "revocations")?,
        retention_refs: parse_ref_sequence(&fields[12], "retention")?,
        diagnostics: parse_string_sequence(&fields[13], "diagnostics")?,
        value: value.clone(),
    };
    validate_cleanup_parsed(&receipt)?;
    debug_assert!(!receipt.receipt_ref.is_empty());
    debug_assert!(!receipt.service_id.is_empty());
    Ok(receipt)
}

/// A record reader that classifies its result as a [`UnitRecord`].
type RecordReader = fn(&PackedValue) -> Result<UnitRecord>;

/// Every service record's label and arity, in the order the shell tried them.
const RECORD_READERS: [(&str, u64, RecordReader); 10] = [
    ("service-manifest-v1", 11, |value| parse_unit_manifest(value).map(UnitRecord::Manifest)),
    ("service-demand-v1", 7, |value| parse_unit_demand(value).map(UnitRecord::Demand)),
    ("service-status-v1", 12, |value| parse_unit_status(value).map(UnitRecord::Status)),
    ("service-supervisor-v1", 7, |value| parse_unit_supervisor(value).map(UnitRecord::Supervisor)),
    ("service-link-v1", 7, |value| parse_unit_link(value).map(UnitRecord::Link)),
    ("service-monitor-v1", 7, |value| parse_unit_monitor(value).map(UnitRecord::Monitor)),
    ("service-restart-policy-v1", 7, |value| {
        parse_unit_restart_policy(value).map(UnitRecord::RestartPolicy)
    }),
    ("service-restart-decision-v1", 14, |value| {
        parse_unit_restart_decision(value).map(UnitRecord::RestartDecision)
    }),
    ("service-lifecycle-receipt-v1", 12, |value| {
        parse_unit_lifecycle_receipt(value).map(UnitRecord::LifecycleReceipt)
    }),
    ("service-cleanup-receipt-v1", 15, |value| {
        parse_unit_cleanup_receipt(value).map(UnitRecord::CleanupReceipt)
    }),
];

/// Classifies `value` by its record label and arity and parses it with that record's reader.
// r[impl molten.sam_service_records_ledger.spec.canonical_records]
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn parse_unit_record(value: &PackedValue) -> Result<UnitRecord> {
    let (_, _, reader) = RECORD_READERS
        .iter()
        .find(|(label, arity, _)| is_symbol_record(value, label, *arity))
        .ok_or_else(|| denied("unknown service record schema"))?;
    reader(value)
}
