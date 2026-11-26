//! Reference predicates: near/far call modes and distributed far-ref lifetimes.

use alloc::collections::BTreeSet;

use molten_preserves_core::build::bool_value;
use molten_preserves_core::build::canonical_hash;
use molten_preserves_core::build::record;
use molten_preserves_core::build::string;
use molten_preserves_core::model::PackedValue;

use super::RuntimeReferenceCallMode;
use super::RuntimeReferenceKind;
use super::receipt::ReceiptInput;
use super::receipt::RuntimePredicateReceipt;
use super::receipt::build_receipt;
use super::receipt::canonical_state_refs;
use super::receipt::decision_for;
use super::receipt::keyed_input;
use super::receipt::optional_ref_record;
use super::receipt::ref_list_value;
use super::receipt::ref_record;
use super::sets::is_subset;
use super::sets::normalized;
use super::sets::require_canonical;
use super::sets::string_set;
use super::sets::validate_sorted_content_refs;

const NEAR_FAR_REFS_PREDICATE: &str = "molten.trellis-runtime.near-far-refs.v1";
const DISTRIBUTED_REF_LIFETIME_PREDICATE: &str = "molten.trellis-runtime.distributed-ref-lifetime.v1";
const NEAR_FAR_CHECKS: &[&str] = &[
    "reference-ref-canonical",
    "live-reference-required",
    "near-ref-synchronous-same-vat",
    "far-ref-asynchronous-only",
];
const LIFETIME_CHECKS: &[&str] = &[
    "distributed-ref-refs-canonical",
    "active-session-required-for-original-far-ref",
    "disconnect-fails-dependent-pending-calls",
    "handoff-requires-admitted-replacement",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeNearFarRefState {
    pub reference_ref: String,
    pub reference_kind: RuntimeReferenceKind,
    pub is_live: bool,
    pub caller_vat_id: String,
    pub target_vat_id: String,
    pub call_mode: RuntimeReferenceCallMode,
}

impl RuntimeNearFarRefState {
    pub fn call_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    fn to_value(&self) -> PackedValue {
        record("runtime-near-far-ref-state-v1", vec![
            ref_record("reference-ref", &self.reference_ref),
            string(self.reference_kind.as_str()),
            bool_value(self.is_live),
            string(&self.caller_vat_id),
            string(&self.target_vat_id),
            string(self.call_mode.as_str()),
        ])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NearFarRefsResult {
    pub is_allowed: bool,
    pub receipt: RuntimePredicateReceipt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeDistributedRefLifetimeState {
    pub far_ref: String,
    pub session_ref: String,
    pub replacement_ref: Option<String>,
    pub is_session_live: bool,
    pub is_handoff_admitted: bool,
    pub pending_call_refs: Vec<String>,
    pub failed_pending_call_refs: Vec<String>,
    pub attempted_use_refs: Vec<String>,
}

impl RuntimeDistributedRefLifetimeState {
    pub fn lifetime_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    fn to_value(&self) -> PackedValue {
        record("runtime-distributed-ref-lifetime-state-v1", vec![
            ref_record("far-ref", &self.far_ref),
            ref_record("session-ref", &self.session_ref),
            optional_ref_record("replacement-ref", self.replacement_ref.as_deref()),
            bool_value(self.is_session_live),
            bool_value(self.is_handoff_admitted),
            ref_list_value("pending-call-refs", &self.pending_call_refs),
            ref_list_value("failed-pending-call-refs", &self.failed_pending_call_refs),
            ref_list_value("attempted-use-refs", &self.attempted_use_refs),
        ])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DistributedRefLifetimeResult {
    pub is_allowed: bool,
    pub receipt: RuntimePredicateReceipt,
}

pub fn evaluate_near_far_refs(state: &RuntimeNearFarRefState) -> NearFarRefsResult {
    let diagnostics = validate_near_far_refs(state);
    let call_ref = state.call_ref();
    let input_value = keyed_input("runtime-predicate-near-far-refs-input-v1", "call-ref", &call_ref, state.to_value());
    let is_allowed = diagnostics.is_empty();
    let receipt = build_receipt(ReceiptInput {
        predicate: NEAR_FAR_REFS_PREDICATE,
        input_value,
        decision: decision_for(&diagnostics),
        state_refs: canonical_state_refs(call_ref, [state.reference_ref.as_str()]),
        checks: NEAR_FAR_CHECKS,
        diagnostics,
    });
    NearFarRefsResult { is_allowed, receipt }
}

pub fn evaluate_distributed_ref_lifetime(state: &RuntimeDistributedRefLifetimeState) -> DistributedRefLifetimeResult {
    let diagnostics = validate_distributed_ref_lifetime(state);
    let lifetime_ref = state.lifetime_ref();
    let input_value = keyed_input(
        "runtime-predicate-distributed-ref-lifetime-input-v1",
        "lifetime-ref",
        &lifetime_ref,
        state.to_value(),
    );
    let candidates = [state.far_ref.as_str(), state.session_ref.as_str()]
        .into_iter()
        .chain(state.replacement_ref.as_deref());
    let is_allowed = diagnostics.is_empty();
    let receipt = build_receipt(ReceiptInput {
        predicate: DISTRIBUTED_REF_LIFETIME_PREDICATE,
        input_value,
        decision: decision_for(&diagnostics),
        state_refs: canonical_state_refs(lifetime_ref, candidates),
        checks: LIFETIME_CHECKS,
        diagnostics,
    });
    DistributedRefLifetimeResult { is_allowed, receipt }
}

fn validate_near_far_refs(state: &RuntimeNearFarRefState) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(8);
    require_canonical(&mut diagnostics, &state.reference_ref, "reference-ref-noncanonical");
    if state.caller_vat_id.is_empty() {
        diagnostics.push("caller-vat-id-empty".to_string());
    }
    if state.target_vat_id.is_empty() {
        diagnostics.push("target-vat-id-empty".to_string());
    }
    if !state.is_live {
        diagnostics.push("reference-not-live".to_string());
    }
    let is_same_vat = state.caller_vat_id == state.target_vat_id;
    let is_synchronous = matches!(state.call_mode, RuntimeReferenceCallMode::Synchronous);
    match state.reference_kind {
        RuntimeReferenceKind::Near if !is_same_vat => {
            diagnostics.push("near-ref-cross-vat".to_string());
            if is_synchronous {
                diagnostics.push("synchronous-call-not-live-same-vat-near-ref".to_string());
            }
        }
        RuntimeReferenceKind::Near => {}
        RuntimeReferenceKind::Far if is_synchronous => diagnostics.push("far-ref-synchronous-call-denied".to_string()),
        RuntimeReferenceKind::Far => {}
    }
    normalized(diagnostics)
}

fn validate_lifetime_refs(state: &RuntimeDistributedRefLifetimeState, diagnostics: &mut Vec<String>) {
    require_canonical(diagnostics, &state.far_ref, "distributed-ref-far-ref-noncanonical");
    require_canonical(diagnostics, &state.session_ref, "distributed-ref-session-ref-noncanonical");
    if let Some(replacement_ref) = state.replacement_ref.as_deref() {
        require_canonical(diagnostics, replacement_ref, "distributed-ref-replacement-ref-noncanonical");
    }
    diagnostics.extend(validate_sorted_content_refs(&state.pending_call_refs, "distributed-ref", "pending-call"));
    diagnostics.extend(validate_sorted_content_refs(
        &state.failed_pending_call_refs,
        "distributed-ref",
        "failed-pending-call",
    ));
    diagnostics.extend(validate_sorted_content_refs(&state.attempted_use_refs, "distributed-ref", "attempted-use"));
}

fn validate_distributed_ref_lifetime(state: &RuntimeDistributedRefLifetimeState) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(24);
    validate_lifetime_refs(state, &mut diagnostics);
    let pending_refs = string_set(&state.pending_call_refs);
    let failed_refs = string_set(&state.failed_pending_call_refs);
    let attempted_refs = string_set(&state.attempted_use_refs);
    if state.is_session_live && state.is_handoff_admitted {
        diagnostics.push("distributed-ref-live-session-with-handoff".to_string());
    }
    if state.is_session_live && state.replacement_ref.is_some() {
        diagnostics.push("distributed-ref-live-session-has-replacement".to_string());
    }
    let is_disconnected = !state.is_session_live && !state.is_handoff_admitted;
    if is_disconnected && !is_subset(&pending_refs, &failed_refs) {
        diagnostics.push("distributed-ref-disconnected-pending-calls-not-failed".to_string());
    }
    if !state.is_session_live && attempted_refs.contains(state.far_ref.as_str()) {
        diagnostics.push("distributed-ref-stale-descriptor-used".to_string());
    }
    if state.is_handoff_admitted {
        validate_handoff(state.replacement_ref.as_deref(), &attempted_refs, &mut diagnostics);
    }
    diagnostics
}

fn validate_handoff(replacement_ref: Option<&str>, attempted_refs: &BTreeSet<&str>, diagnostics: &mut Vec<String>) {
    let Some(replacement_ref) = replacement_ref else {
        diagnostics.push("distributed-ref-handoff-replacement-missing".to_string());
        return;
    };
    let replacement_refs: BTreeSet<&str> = [replacement_ref].into_iter().collect();
    if !is_subset(attempted_refs, &replacement_refs) {
        diagnostics.push("distributed-ref-handoff-use-not-replacement".to_string());
    }
}
