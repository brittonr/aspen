//! Authority predicates: object authority endowment and rights amplification.

use molten_preserves_core::build::canonical_hash;
use molten_preserves_core::build::record;
use molten_preserves_core::build::string;
use molten_preserves_core::model::PackedValue;

use super::RuntimeObjectAuthorityKind;
use super::receipt::ReceiptInput;
use super::receipt::RuntimePredicateReceipt;
use super::receipt::build_receipt;
use super::receipt::canonical_state_refs;
use super::receipt::decision_for;
use super::receipt::keyed_input;
use super::receipt::ref_list_value;
use super::receipt::ref_record;
use super::sets::is_subset;
use super::sets::require_canonical;
use super::sets::string_set;
use super::sets::validate_sorted_content_refs;

const OBJECT_AUTHORITY_PREDICATE: &str = "molten.trellis-runtime.object-authority.v1";
const RIGHTS_AMPLIFICATION_PREDICATE: &str = "molten.trellis-runtime.rights-amplification.v1";
const OBJECT_AUTHORITY_CHECKS: &[&str] = &[
    "object-authority-refs-canonical",
    "new-object-starts-without-ambient-authority",
    "requested-authority-explicitly-endowed",
    "requested-authority-policy-admitted",
];
const RIGHTS_AMPLIFICATION_CHECKS: &[&str] = &[
    "rights-amplification-refs-canonical",
    "matching-private-brand-required",
    "recovered-authority-subset-sealed",
    "no-ambient-identity-amplification",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeObjectAuthorityState {
    pub object_ref: String,
    pub requested_authority_ref: String,
    pub requested_authority_kind: RuntimeObjectAuthorityKind,
    pub endowed_authority_refs: Vec<String>,
    pub admitted_authority_refs: Vec<String>,
}

impl RuntimeObjectAuthorityState {
    pub fn authority_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    fn to_value(&self) -> PackedValue {
        record("runtime-object-authority-state-v1", vec![
            ref_record("object-ref", &self.object_ref),
            ref_record("requested-authority-ref", &self.requested_authority_ref),
            string(self.requested_authority_kind.as_str()),
            ref_list_value("endowed-authority-refs", &self.endowed_authority_refs),
            ref_list_value("admitted-authority-refs", &self.admitted_authority_refs),
        ])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectAuthorityResult {
    pub is_allowed: bool,
    pub receipt: RuntimePredicateReceipt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeRightsAmplificationState {
    pub holder_object_ref: String,
    pub sealed_value_ref: String,
    pub sealer_brand_ref: String,
    pub unsealer_brand_ref: String,
    pub sealed_authority_refs: Vec<String>,
    pub recovered_authority_refs: Vec<String>,
}

impl RuntimeRightsAmplificationState {
    pub fn amplification_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    fn to_value(&self) -> PackedValue {
        record("runtime-rights-amplification-state-v1", vec![
            ref_record("holder-object-ref", &self.holder_object_ref),
            ref_record("sealed-value-ref", &self.sealed_value_ref),
            ref_record("sealer-brand-ref", &self.sealer_brand_ref),
            ref_record("unsealer-brand-ref", &self.unsealer_brand_ref),
            ref_list_value("sealed-authority-refs", &self.sealed_authority_refs),
            ref_list_value("recovered-authority-refs", &self.recovered_authority_refs),
        ])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RightsAmplificationResult {
    pub is_allowed: bool,
    pub receipt: RuntimePredicateReceipt,
}

pub fn evaluate_object_authority(state: &RuntimeObjectAuthorityState) -> ObjectAuthorityResult {
    let diagnostics = validate_object_authority(state);
    let authority_ref = state.authority_ref();
    let input_value =
        keyed_input("runtime-predicate-object-authority-input-v1", "authority-ref", &authority_ref, state.to_value());
    let candidates = [state.object_ref.as_str(), state.requested_authority_ref.as_str()];
    let is_allowed = diagnostics.is_empty();
    let receipt = build_receipt(ReceiptInput {
        predicate: OBJECT_AUTHORITY_PREDICATE,
        input_value,
        decision: decision_for(&diagnostics),
        state_refs: canonical_state_refs(authority_ref, candidates),
        checks: OBJECT_AUTHORITY_CHECKS,
        diagnostics,
    });
    ObjectAuthorityResult { is_allowed, receipt }
}

pub fn evaluate_rights_amplification(state: &RuntimeRightsAmplificationState) -> RightsAmplificationResult {
    let diagnostics = validate_rights_amplification(state);
    let amplification_ref = state.amplification_ref();
    let input_value = keyed_input(
        "runtime-predicate-rights-amplification-input-v1",
        "amplification-ref",
        &amplification_ref,
        state.to_value(),
    );
    let candidates = [
        state.holder_object_ref.as_str(),
        state.sealed_value_ref.as_str(),
        state.sealer_brand_ref.as_str(),
    ];
    let is_allowed = diagnostics.is_empty();
    let receipt = build_receipt(ReceiptInput {
        predicate: RIGHTS_AMPLIFICATION_PREDICATE,
        input_value,
        decision: decision_for(&diagnostics),
        state_refs: canonical_state_refs(amplification_ref, candidates),
        checks: RIGHTS_AMPLIFICATION_CHECKS,
        diagnostics,
    });
    RightsAmplificationResult { is_allowed, receipt }
}

fn validate_object_authority(state: &RuntimeObjectAuthorityState) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(16);
    require_canonical(&mut diagnostics, &state.object_ref, "object-authority-object-ref-noncanonical");
    require_canonical(&mut diagnostics, &state.requested_authority_ref, "object-authority-requested-ref-noncanonical");
    diagnostics.extend(validate_sorted_content_refs(&state.endowed_authority_refs, "object-authority", "endowed"));
    diagnostics.extend(validate_sorted_content_refs(&state.admitted_authority_refs, "object-authority", "admitted"));
    let requested_ref = state.requested_authority_ref.as_str();
    let endowed_refs = string_set(&state.endowed_authority_refs);
    let admitted_refs = string_set(&state.admitted_authority_refs);
    if !endowed_refs.contains(requested_ref) {
        diagnostics.push("object-authority-not-endowed".to_string());
    }
    if !admitted_refs.contains(requested_ref) {
        diagnostics.push("object-authority-not-policy-admitted".to_string());
    }
    if !is_subset(&endowed_refs, &admitted_refs) {
        diagnostics.push("object-authority-endowment-not-admitted".to_string());
    }
    diagnostics
}

fn validate_amplification_refs(state: &RuntimeRightsAmplificationState, diagnostics: &mut Vec<String>) {
    require_canonical(diagnostics, &state.holder_object_ref, "rights-amplification-holder-ref-noncanonical");
    require_canonical(diagnostics, &state.sealed_value_ref, "rights-amplification-sealed-value-ref-noncanonical");
    require_canonical(diagnostics, &state.sealer_brand_ref, "rights-amplification-sealer-brand-ref-noncanonical");
    require_canonical(diagnostics, &state.unsealer_brand_ref, "rights-amplification-unsealer-brand-ref-noncanonical");
    diagnostics.extend(validate_sorted_content_refs(
        &state.sealed_authority_refs,
        "rights-amplification",
        "sealed-authority",
    ));
    diagnostics.extend(validate_sorted_content_refs(
        &state.recovered_authority_refs,
        "rights-amplification",
        "recovered-authority",
    ));
}

fn validate_rights_amplification(state: &RuntimeRightsAmplificationState) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(16);
    validate_amplification_refs(state, &mut diagnostics);
    if state.sealed_authority_refs.is_empty() {
        diagnostics.push("rights-amplification-empty-sealed-authority".to_string());
    }
    if state.recovered_authority_refs.is_empty() {
        diagnostics.push("rights-amplification-empty-recovered-authority".to_string());
    }
    if state.sealer_brand_ref != state.unsealer_brand_ref {
        diagnostics.push("rights-amplification-brand-mismatch".to_string());
    }
    let sealed_refs = string_set(&state.sealed_authority_refs);
    let recovered_refs = string_set(&state.recovered_authority_refs);
    if !is_subset(&recovered_refs, &sealed_refs) {
        diagnostics.push("rights-amplification-recovered-authority-not-sealed".to_string());
    }
    diagnostics
}
