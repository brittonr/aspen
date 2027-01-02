//! Authority predicates: object authority endowment and rights amplification.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::attestation::*;
use super::sets::*;
use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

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
        let label = molten_preserves_core::view::FieldLabel;
        record("runtime-object-authority-state-v1", vec![
            ref_record(label("object-ref"), &self.object_ref),
            ref_record(label("requested-authority-ref"), &self.requested_authority_ref),
            string(self.requested_authority_kind.as_str()),
            ref_list_value("endowed-authority-refs", &self.endowed_authority_refs),
            ref_list_value("admitted-authority-refs", &self.admitted_authority_refs),
        ])
    }
}

pub type ObjectAuthorityResult = RuntimePredicateResult;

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
        let label = molten_preserves_core::view::FieldLabel;
        record("runtime-rights-amplification-state-v1", vec![
            ref_record(label("holder-object-ref"), &self.holder_object_ref),
            ref_record(label("sealed-value-ref"), &self.sealed_value_ref),
            ref_record(label("sealer-brand-ref"), &self.sealer_brand_ref),
            ref_record(label("unsealer-brand-ref"), &self.unsealer_brand_ref),
            ref_list_value("sealed-authority-refs", &self.sealed_authority_refs),
            ref_list_value("recovered-authority-refs", &self.recovered_authority_refs),
        ])
    }
}

pub type RightsAmplificationResult = RuntimePredicateResult;

pub fn evaluate_object_authority(state: &RuntimeObjectAuthorityState) -> ObjectAuthorityResult {
    let diagnostics = validate_object_authority(state);
    let authority_ref = state.authority_ref();
    let input_value = keyed_input(KeyedInput {
        label: "runtime-predicate-object-authority-input-v1",
        key_label: "authority-ref",
        key: &authority_ref,
        state: state.to_value(),
    });
    let candidates = [state.object_ref.as_str(), state.requested_authority_ref.as_str()];
    RuntimePredicateResult::from_diagnostics(PredicateResultInput {
        predicate: OBJECT_AUTHORITY_PREDICATE,
        input_value,
        state_refs: canonical_state_refs(authority_ref, candidates),
        checks: OBJECT_AUTHORITY_CHECKS,
        diagnostics,
    })
}

pub fn evaluate_rights_amplification(state: &RuntimeRightsAmplificationState) -> RightsAmplificationResult {
    let diagnostics = validate_rights_amplification(state);
    let amplification_ref = state.amplification_ref();
    let input_value = keyed_input(KeyedInput {
        label: "runtime-predicate-rights-amplification-input-v1",
        key_label: "amplification-ref",
        key: &amplification_ref,
        state: state.to_value(),
    });
    let candidates = [
        state.holder_object_ref.as_str(),
        state.sealed_value_ref.as_str(),
        state.sealer_brand_ref.as_str(),
    ];
    debug_assert!(!amplification_ref.is_empty());
    debug_assert!(!RIGHTS_AMPLIFICATION_CHECKS.is_empty());
    RuntimePredicateResult::from_diagnostics(PredicateResultInput {
        predicate: RIGHTS_AMPLIFICATION_PREDICATE,
        input_value,
        state_refs: canonical_state_refs(amplification_ref, candidates),
        checks: RIGHTS_AMPLIFICATION_CHECKS,
        diagnostics,
    })
}

fn validate_object_authority(state: &RuntimeObjectAuthorityState) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(16);
    diagnostics.extend(noncanonical_diagnostic(
        &state.object_ref,
        DiagnosticCode("object-authority-object-ref-noncanonical"),
    ));
    diagnostics.extend(noncanonical_diagnostic(
        &state.requested_authority_ref,
        DiagnosticCode("object-authority-requested-ref-noncanonical"),
    ));
    diagnostics.extend(validate_sorted_content_refs(
        &state.endowed_authority_refs,
        molten_preserves_core::view::RecordField {
            record: "object-authority",
            field: "endowed",
        },
    ));
    diagnostics.extend(validate_sorted_content_refs(
        &state.admitted_authority_refs,
        molten_preserves_core::view::RecordField {
            record: "object-authority",
            field: "admitted",
        },
    ));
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
    debug_assert!(endowed_refs.len() <= state.endowed_authority_refs.len());
    debug_assert!(admitted_refs.len() <= state.admitted_authority_refs.len());
    diagnostics
}

fn validate_amplification_refs(state: &RuntimeRightsAmplificationState) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(16);
    diagnostics.extend(noncanonical_diagnostic(
        &state.holder_object_ref,
        DiagnosticCode("rights-amplification-holder-ref-noncanonical"),
    ));
    diagnostics.extend(noncanonical_diagnostic(
        &state.sealed_value_ref,
        DiagnosticCode("rights-amplification-sealed-value-ref-noncanonical"),
    ));
    diagnostics.extend(noncanonical_diagnostic(
        &state.sealer_brand_ref,
        DiagnosticCode("rights-amplification-sealer-brand-ref-noncanonical"),
    ));
    diagnostics.extend(noncanonical_diagnostic(
        &state.unsealer_brand_ref,
        DiagnosticCode("rights-amplification-unsealer-brand-ref-noncanonical"),
    ));
    diagnostics.extend(validate_sorted_content_refs(
        &state.sealed_authority_refs,
        molten_preserves_core::view::RecordField {
            record: "rights-amplification",
            field: "sealed-authority",
        },
    ));
    diagnostics.extend(validate_sorted_content_refs(
        &state.recovered_authority_refs,
        molten_preserves_core::view::RecordField {
            record: "rights-amplification",
            field: "recovered-authority",
        },
    ));
    debug_assert!(diagnostics.iter().all(|item| !item.is_empty()));
    debug_assert!(diagnostics.capacity() >= diagnostics.len());
    diagnostics
}

fn validate_rights_amplification(state: &RuntimeRightsAmplificationState) -> Vec<String> {
    let mut diagnostics = validate_amplification_refs(state);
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
