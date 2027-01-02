//! Cleanup predicates: revocation cleanup and vat rollback cleanup.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::attestation::*;
use super::sets::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const REVOCATION_CLEANUP_PREDICATE: &str = "molten.trellis-runtime.revocation-cleanup.v1";
const VAT_ROLLBACK_CLEANUP_PREDICATE: &str = "molten.trellis-runtime.vat-rollback-cleanup.v1";
const REVOCATION_CHECKS: &[&str] = &[
    "revoked-refs-canonical",
    "revoked-refs-deny-future-use",
    "dependent-assertions-cleaned",
    "dependent-subscriptions-cleaned",
    "pending-calls-cleaned",
    "child-refs-cleaned",
];
const VAT_ROLLBACK_CHECKS: &[&str] = &[
    "rollback-receipt-canonical",
    "rollback-preserves-snapshot-ref",
    "rolled-back-assertions-cleaned",
    "rolled-back-observers-cleaned",
    "rolled-back-pending-calls-cleaned",
    "rolled-back-authority-snapshots-cleaned",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeRevocationCleanupState {
    pub revoked_refs: Vec<String>,
    pub attempted_use_refs: Vec<String>,
    pub remaining_assertion_refs: Vec<String>,
    pub remaining_subscription_refs: Vec<String>,
    pub remaining_pending_call_refs: Vec<String>,
    pub remaining_child_refs: Vec<String>,
}

impl RuntimeRevocationCleanupState {
    pub fn cleanup_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    fn to_value(&self) -> PackedValue {
        record("runtime-revocation-cleanup-state-v1", vec![
            ref_list_value("revoked-refs", &self.revoked_refs),
            ref_list_value("attempted-use-refs", &self.attempted_use_refs),
            ref_list_value("remaining-assertion-refs", &self.remaining_assertion_refs),
            ref_list_value("remaining-subscription-refs", &self.remaining_subscription_refs),
            ref_list_value("remaining-pending-call-refs", &self.remaining_pending_call_refs),
            ref_list_value("remaining-child-refs", &self.remaining_child_refs),
        ])
    }
}

pub type RevocationCleanupResult = RuntimePredicateResult;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeVatRollbackCleanupState {
    pub rollback_receipt_ref: String,
    pub before_snapshot_ref: String,
    pub final_snapshot_ref: String,
    pub rolled_back_refs: Vec<String>,
    pub remaining_assertion_refs: Vec<String>,
    pub remaining_observer_refs: Vec<String>,
    pub remaining_pending_call_refs: Vec<String>,
    pub remaining_authority_snapshot_refs: Vec<String>,
}

impl RuntimeVatRollbackCleanupState {
    pub fn cleanup_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    fn to_value(&self) -> PackedValue {
        let label = molten_preserves_core::view::FieldLabel;
        record("runtime-vat-rollback-cleanup-state-v1", vec![
            ref_record(label("rollback-receipt-ref"), &self.rollback_receipt_ref),
            ref_record(label("before-snapshot-ref"), &self.before_snapshot_ref),
            ref_record(label("final-snapshot-ref"), &self.final_snapshot_ref),
            ref_list_value("rolled-back-refs", &self.rolled_back_refs),
            ref_list_value("remaining-assertion-refs", &self.remaining_assertion_refs),
            ref_list_value("remaining-observer-refs", &self.remaining_observer_refs),
            ref_list_value("remaining-pending-call-refs", &self.remaining_pending_call_refs),
            ref_list_value("remaining-authority-snapshot-refs", &self.remaining_authority_snapshot_refs),
        ])
    }
}

pub type VatRollbackCleanupResult = RuntimePredicateResult;

pub fn evaluate_revocation_cleanup(state: &RuntimeRevocationCleanupState) -> RevocationCleanupResult {
    let diagnostics = validate_revocation_cleanup(state);
    let cleanup_ref = state.cleanup_ref();
    let input_value = keyed_input(KeyedInput {
        label: "runtime-predicate-revocation-cleanup-input-v1",
        key_label: "cleanup-ref",
        key: &cleanup_ref,
        state: state.to_value(),
    });
    RuntimePredicateResult::from_diagnostics(PredicateResultInput {
        predicate: REVOCATION_CLEANUP_PREDICATE,
        input_value,
        state_refs: vec![cleanup_ref],
        checks: REVOCATION_CHECKS,
        diagnostics,
    })
}

// r[impl molten.vat_ref_state_proof.rollback_cleanup]
pub fn evaluate_vat_rollback_cleanup(state: &RuntimeVatRollbackCleanupState) -> VatRollbackCleanupResult {
    let diagnostics = validate_vat_rollback_cleanup(state);
    let cleanup_ref = state.cleanup_ref();
    let input_value = keyed_input(KeyedInput {
        label: "runtime-predicate-vat-rollback-cleanup-input-v1",
        key_label: "cleanup-ref",
        key: &cleanup_ref,
        state: state.to_value(),
    });
    let candidates = [
        state.rollback_receipt_ref.as_str(),
        state.before_snapshot_ref.as_str(),
        state.final_snapshot_ref.as_str(),
    ];
    debug_assert!(!cleanup_ref.is_empty());
    debug_assert!(!VAT_ROLLBACK_CHECKS.is_empty());
    RuntimePredicateResult::from_diagnostics(PredicateResultInput {
        predicate: VAT_ROLLBACK_CLEANUP_PREDICATE,
        input_value,
        state_refs: canonical_state_refs(cleanup_ref, candidates),
        checks: VAT_ROLLBACK_CHECKS,
        diagnostics,
    })
}

fn validate_revocation_cleanup(state: &RuntimeRevocationCleanupState) -> Vec<String> {
    let lists = [
        (&state.revoked_refs, "revoked"),
        (&state.attempted_use_refs, "attempted-use"),
        (&state.remaining_assertion_refs, "remaining-assertion"),
        (&state.remaining_subscription_refs, "remaining-subscription"),
        (&state.remaining_pending_call_refs, "remaining-pending-call"),
        (&state.remaining_child_refs, "remaining-child"),
    ];
    let mut diagnostics = Vec::with_capacity(16);
    for (refs, field) in lists {
        diagnostics.extend(validate_sorted_content_refs(refs, molten_preserves_core::view::RecordField {
            record: "revocation",
            field,
        }));
    }
    let revoked_refs = string_set(&state.revoked_refs);
    let leaks = [
        (&state.attempted_use_refs, "revoked-ref-used-after-revocation"),
        (&state.remaining_assertion_refs, "revoked-dependent-assertion-not-cleaned"),
        (&state.remaining_subscription_refs, "revoked-dependent-subscription-not-cleaned"),
        (&state.remaining_pending_call_refs, "revoked-pending-call-not-cleaned"),
        (&state.remaining_child_refs, "revoked-child-ref-not-cleaned"),
    ];
    diagnostics.extend(
        leaks
            .into_iter()
            .filter(|(refs, _)| has_revoked_intersection(&revoked_refs, refs))
            .map(|(_, diagnostic)| diagnostic.to_string()),
    );
    debug_assert!(revoked_refs.len() <= state.revoked_refs.len());
    debug_assert_eq!(lists.len(), 6);
    normalized(diagnostics)
}

fn validate_vat_rollback_cleanup(state: &RuntimeVatRollbackCleanupState) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(16);
    diagnostics.extend(noncanonical_diagnostic(
        &state.rollback_receipt_ref,
        DiagnosticCode("vat-rollback-receipt-ref-noncanonical"),
    ));
    diagnostics.extend(noncanonical_diagnostic(
        &state.before_snapshot_ref,
        DiagnosticCode("vat-rollback-before-snapshot-ref-noncanonical"),
    ));
    diagnostics.extend(noncanonical_diagnostic(
        &state.final_snapshot_ref,
        DiagnosticCode("vat-rollback-final-snapshot-ref-noncanonical"),
    ));
    let lists = [
        (&state.rolled_back_refs, "rolled-back", ""),
        (&state.remaining_assertion_refs, "remaining-assertion", "vat-rollback-assertion-leak"),
        (&state.remaining_observer_refs, "remaining-observer", "vat-rollback-observer-leak"),
        (&state.remaining_pending_call_refs, "remaining-pending-call", "vat-rollback-pending-call-leak"),
        (
            &state.remaining_authority_snapshot_refs,
            "remaining-authority-snapshot",
            "vat-rollback-authority-snapshot-leak",
        ),
    ];
    for (refs, field, _) in lists {
        diagnostics.extend(validate_sorted_content_refs(refs, molten_preserves_core::view::RecordField {
            record: "vat-rollback",
            field,
        }));
    }
    if state.before_snapshot_ref != state.final_snapshot_ref {
        diagnostics.push("vat-rollback-final-snapshot-changed".to_string());
    }
    let rolled_back_refs = string_set(&state.rolled_back_refs);
    diagnostics.extend(
        lists
            .into_iter()
            .skip(1)
            .filter(|(refs, _, _)| has_revoked_intersection(&rolled_back_refs, refs))
            .map(|(_, _, leak)| leak.to_string()),
    );
    debug_assert!(rolled_back_refs.len() <= state.rolled_back_refs.len());
    debug_assert_eq!(lists.len(), 5);
    normalized(diagnostics)
}
