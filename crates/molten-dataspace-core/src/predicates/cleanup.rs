//! Cleanup predicates: revocation cleanup and vat rollback cleanup.

use molten_preserves_core::build::canonical_hash;
use molten_preserves_core::build::record;
use molten_preserves_core::model::PackedValue;

use super::receipt::ReceiptInput;
use super::receipt::RuntimePredicateReceipt;
use super::receipt::build_receipt;
use super::receipt::canonical_state_refs;
use super::receipt::decision_for;
use super::receipt::keyed_input;
use super::receipt::ref_list_value;
use super::receipt::ref_record;
use super::sets::has_revoked_intersection;
use super::sets::normalized;
use super::sets::require_canonical;
use super::sets::string_set;
use super::sets::validate_sorted_content_refs;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevocationCleanupResult {
    pub is_allowed: bool,
    pub receipt: RuntimePredicateReceipt,
}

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
        record("runtime-vat-rollback-cleanup-state-v1", vec![
            ref_record("rollback-receipt-ref", &self.rollback_receipt_ref),
            ref_record("before-snapshot-ref", &self.before_snapshot_ref),
            ref_record("final-snapshot-ref", &self.final_snapshot_ref),
            ref_list_value("rolled-back-refs", &self.rolled_back_refs),
            ref_list_value("remaining-assertion-refs", &self.remaining_assertion_refs),
            ref_list_value("remaining-observer-refs", &self.remaining_observer_refs),
            ref_list_value("remaining-pending-call-refs", &self.remaining_pending_call_refs),
            ref_list_value("remaining-authority-snapshot-refs", &self.remaining_authority_snapshot_refs),
        ])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VatRollbackCleanupResult {
    pub is_allowed: bool,
    pub receipt: RuntimePredicateReceipt,
}

pub fn evaluate_revocation_cleanup(state: &RuntimeRevocationCleanupState) -> RevocationCleanupResult {
    let diagnostics = validate_revocation_cleanup(state);
    let cleanup_ref = state.cleanup_ref();
    let input_value =
        keyed_input("runtime-predicate-revocation-cleanup-input-v1", "cleanup-ref", &cleanup_ref, state.to_value());
    let is_allowed = diagnostics.is_empty();
    let receipt = build_receipt(ReceiptInput {
        predicate: REVOCATION_CLEANUP_PREDICATE,
        input_value,
        decision: decision_for(&diagnostics),
        state_refs: vec![cleanup_ref],
        checks: REVOCATION_CHECKS,
        diagnostics,
    });
    RevocationCleanupResult { is_allowed, receipt }
}

// r[impl molten.vat_ref_state_proof.rollback_cleanup]
pub fn evaluate_vat_rollback_cleanup(state: &RuntimeVatRollbackCleanupState) -> VatRollbackCleanupResult {
    let diagnostics = validate_vat_rollback_cleanup(state);
    let cleanup_ref = state.cleanup_ref();
    let input_value =
        keyed_input("runtime-predicate-vat-rollback-cleanup-input-v1", "cleanup-ref", &cleanup_ref, state.to_value());
    let candidates = [
        state.rollback_receipt_ref.as_str(),
        state.before_snapshot_ref.as_str(),
        state.final_snapshot_ref.as_str(),
    ];
    let is_allowed = diagnostics.is_empty();
    let receipt = build_receipt(ReceiptInput {
        predicate: VAT_ROLLBACK_CLEANUP_PREDICATE,
        input_value,
        decision: decision_for(&diagnostics),
        state_refs: canonical_state_refs(cleanup_ref, candidates),
        checks: VAT_ROLLBACK_CHECKS,
        diagnostics,
    });
    VatRollbackCleanupResult { is_allowed, receipt }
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
        diagnostics.extend(validate_sorted_content_refs(refs, "revocation", field));
    }
    let revoked_refs = string_set(&state.revoked_refs);
    let leaks = [
        (&state.attempted_use_refs, "revoked-ref-used-after-revocation"),
        (&state.remaining_assertion_refs, "revoked-dependent-assertion-not-cleaned"),
        (&state.remaining_subscription_refs, "revoked-dependent-subscription-not-cleaned"),
        (&state.remaining_pending_call_refs, "revoked-pending-call-not-cleaned"),
        (&state.remaining_child_refs, "revoked-child-ref-not-cleaned"),
    ];
    for (refs, diagnostic) in leaks {
        if has_revoked_intersection(&revoked_refs, refs) {
            diagnostics.push(diagnostic.to_string());
        }
    }
    normalized(diagnostics)
}

fn validate_vat_rollback_cleanup(state: &RuntimeVatRollbackCleanupState) -> Vec<String> {
    let mut diagnostics = Vec::new();
    require_canonical(&mut diagnostics, &state.rollback_receipt_ref, "vat-rollback-receipt-ref-noncanonical");
    require_canonical(&mut diagnostics, &state.before_snapshot_ref, "vat-rollback-before-snapshot-ref-noncanonical");
    require_canonical(&mut diagnostics, &state.final_snapshot_ref, "vat-rollback-final-snapshot-ref-noncanonical");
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
        diagnostics.extend(validate_sorted_content_refs(refs, "vat-rollback", field));
    }
    if state.before_snapshot_ref != state.final_snapshot_ref {
        diagnostics.push("vat-rollback-final-snapshot-changed".to_string());
    }
    let rolled_back_refs = string_set(&state.rolled_back_refs);
    for (refs, _, leak) in lists.into_iter().skip(1) {
        if has_revoked_intersection(&rolled_back_refs, refs) {
            diagnostics.push(leak.to_string());
        }
    }
    normalized(diagnostics)
}
