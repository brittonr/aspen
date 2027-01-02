//! Re-derives a transition receipt from its transition record and checks every binding.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

mod readers;

use readers::*;

use crate::denial::*;
use crate::phases::records::*;
use crate::phases::transitions::*;
use crate::phases::values::*;
use crate::phases::vocabulary::*;

const FIELD_VALUE_INDEX: usize = 0;
const FIELD_SECOND_VALUE_INDEX: usize = 1;
const ENTITY_FIELD_ARITY: u64 = 2;
const STATE_FIELD_ARITY: u64 = 2;
const TRANSITION_VALUE_ARITY: u64 = 11;
const TRANSITION_SCHEMA_INDEX: usize = 0;
const TRANSITION_ENTITY_INDEX: usize = 1;
const TRANSITION_STATE_INDEX: usize = 2;
const TRANSITION_ACTION_INDEX: usize = 3;
const TRANSITION_CAUSE_INDEX: usize = 4;
const TRANSITION_POLICY_INDEX: usize = 5;
const TRANSITION_RESOURCES_INDEX: usize = 6;
const TRANSITION_EVIDENCE_INDEX: usize = 7;
const TRANSITION_SUPERVISOR_INDEX: usize = 8;
const TRANSITION_LOGICAL_STEP_INDEX: usize = 9;
const TRANSITION_CHECKS_INDEX: usize = 10;
const RECEIPT_VALUE_ARITY: u64 = 5;
const RECEIPT_SCHEMA_INDEX: usize = 0;
const RECEIPT_TRANSITION_INDEX: usize = 1;
const RECEIPT_DECISION_INDEX: usize = 2;
const RECEIPT_DIAGNOSTICS_INDEX: usize = 3;
const RECEIPT_CHECKS_INDEX: usize = 4;

/// Validates a transition receipt against the transition record it names: the record must be the
/// canonical record of its own parsed input, and the receipt's transition ref, diagnostics and
/// decision must be the ones that input derives; `expected_receipt_ref` pins the receipt identity.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn validate_transition_receipt(
    transition_value: &PackedValue,
    receipt_value: &PackedValue,
    expected_receipt_ref: Option<&str>,
) -> Result<TransitionReceiptValidation> {
    let input = parse_transition_value(transition_value)?;
    let expected_transition = transition_record(&input)?;
    if expected_transition.value != *transition_value {
        return Err(denial("lifecycle transition value does not match parsed transition input"));
    }
    let transition_ref = canonical_hash(transition_value);
    if transition_ref != expected_transition.transition_ref {
        return Err(denial("lifecycle transition ref mismatch"));
    }
    let receipt = parse_transition_receipt_value(receipt_value, expected_receipt_ref)?;
    if receipt.transition_ref != transition_ref {
        return Err(denial("lifecycle receipt transition ref mismatch"));
    }
    let expected_diagnostics = transition_diagnostics(&input);
    if receipt.diagnostics != expected_diagnostics {
        return Err(denial("lifecycle receipt diagnostics mismatch"));
    }
    if receipt.decision != decision_for(&expected_diagnostics, "pass") {
        return Err(denial("lifecycle receipt decision mismatch"));
    }
    debug_assert_eq!(receipt.transition_ref, transition_ref);
    debug_assert_eq!(receipt.diagnostics, expected_diagnostics);
    Ok(receipt)
}

fn parse_transition_value(value: &PackedValue) -> Result<TransitionInput> {
    let fields = simple_record(value, "lifecycle-transition-v1", TRANSITION_VALUE_ARITY)?;
    require_schema(
        &fields[TRANSITION_SCHEMA_INDEX],
        LIFECYCLE_TRANSITION_SCHEMA,
        molten_preserves_core::view::FieldLabel("lifecycle transition"),
    )?;
    let entity = simple_record_field(&fields[TRANSITION_ENTITY_INDEX], "entity", ENTITY_FIELD_ARITY)?;
    let state = simple_record_field(&fields[TRANSITION_STATE_INDEX], "state", STATE_FIELD_ARITY)?;
    let from_state = record_state(&state[FIELD_VALUE_INDEX], "from")?;
    let to_state = record_state(&state[FIELD_SECOND_VALUE_INDEX], "to")?;
    let supervisor_ref = record_optional_ref(&fields[TRANSITION_SUPERVISOR_INDEX], "supervisor")?;
    let input = TransitionInput {
        entity_kind: parse_entity_kind(&required_string(&entity[FIELD_VALUE_INDEX], "entity kind")?)?,
        entity_id: required_string(&entity[FIELD_SECOND_VALUE_INDEX], "entity id")?,
        from_state,
        to_state,
        action: parse_action(&record_string(&fields[TRANSITION_ACTION_INDEX], "action")?)?,
        cause: record_string(&fields[TRANSITION_CAUSE_INDEX], "cause")?,
        policy_refs: record_string_sequence(&fields[TRANSITION_POLICY_INDEX], "policy")?,
        resource_refs: record_string_sequence(&fields[TRANSITION_RESOURCES_INDEX], "resources")?,
        evidence_refs: record_string_sequence(&fields[TRANSITION_EVIDENCE_INDEX], "evidence")?,
        supervisor_ref,
        logical_step: record_u64(&fields[TRANSITION_LOGICAL_STEP_INDEX], "logical-step")?,
    };
    if fields[TRANSITION_CHECKS_INDEX] != lifecycle_checks() {
        return Err(denial("lifecycle transition checks mismatch"));
    }
    validate_transition_input(&input)?;
    debug_assert!(!input.cause.trim().is_empty());
    debug_assert!(!input.entity_id.trim().is_empty());
    Ok(input)
}

fn parse_transition_receipt_value(
    receipt_value: &PackedValue,
    expected_receipt_ref: Option<&str>,
) -> Result<TransitionReceiptValidation> {
    let fields = simple_record(receipt_value, "lifecycle-transition-receipt-v1", RECEIPT_VALUE_ARITY)?;
    require_schema(
        &fields[RECEIPT_SCHEMA_INDEX],
        LIFECYCLE_TRANSITION_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("lifecycle transition receipt"),
    )?;
    let transition_ref = record_string(&fields[RECEIPT_TRANSITION_INDEX], "transition")?;
    validate_content_ref(&transition_ref)?;
    let decision = record_string(&fields[RECEIPT_DECISION_INDEX], "decision")?;
    if decision != "pass" && decision != "deny" {
        return Err(denial("lifecycle receipt decision must be pass or deny"));
    }
    let diagnostics = record_string_sequence(&fields[RECEIPT_DIAGNOSTICS_INDEX], "diagnostics")?;
    if diagnostics.len() > MAX_DIAGNOSTICS {
        return Err(denial("lifecycle receipt diagnostics exceed bound"));
    }
    if fields[RECEIPT_CHECKS_INDEX] != lifecycle_checks() {
        return Err(denial("lifecycle receipt checks mismatch"));
    }
    let receipt_ref = canonical_hash(receipt_value);
    if expected_receipt_ref.is_some_and(|expected| receipt_ref != expected) {
        return Err(denial("lifecycle receipt hash mismatch"));
    }
    debug_assert!(matches!(decision.as_str(), "pass" | "deny"));
    debug_assert!(diagnostics.len() <= MAX_DIAGNOSTICS);
    Ok(TransitionReceiptValidation {
        receipt_ref,
        transition_ref,
        decision,
        diagnostics,
        value: receipt_value.clone(),
    })
}
