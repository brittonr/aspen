//! Coordination receipts: the decision, read mode, control-plane evidence, transition, and
//! dataspace assertions of one applied request.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod shift;

pub use shift::*;

const COORDINATION_RECEIPT_FIELD_COUNT: u64 = 13;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub service: String,
    pub operation: String,
    pub read_consistency_mode: String,
    pub request_ref: String,
    pub raft_receipt_ref: Option<String>,
    pub token_ref: Option<String>,
    pub state_ref: String,
    pub transition_kind: String,
    pub before_state_ref: String,
    pub after_state_ref: Option<String>,
    pub preserved_state_ref: Option<String>,
    pub output_refs: Vec<String>,
    pub control_plane_intent_ref: Option<String>,
    pub prior_receipt_ref: Option<String>,
    pub dataspace_assertion_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: molten_preserves_core::model::PackedValue,
}

#[derive(Debug, Clone, Copy)]
pub struct ReceiptValueInput<'a> {
    pub decision: &'a str,
    pub service: &'a str,
    pub operation: &'a str,
    pub read_consistency_mode: &'a str,
    pub request_ref: &'a str,
    pub raft_receipt_ref: Option<&'a str>,
    pub token_ref: Option<&'a str>,
    pub state_ref: &'a str,
    pub transition: ReceiptTransitionInput<'a>,
    pub dataspace_assertion_refs: &'a [String],
    pub diagnostics: &'a [String],
    pub checks: &'a [(&'a str, &'a str)],
}

fn validate_receipt_input(input: &ReceiptValueInput<'_>) -> crate::denial::Result<()> {
    crate::checks::validate_decision(input.decision)?;
    crate::checks::validate_service(input.service)?;
    crate::checks::validate_operation(crate::checks::ServiceOperation {
        service: input.service,
        operation: input.operation,
    })?;
    crate::checks::validate_read_consistency_mode(input.read_consistency_mode)?;
    crate::refcheck::validate_ref(input.request_ref, crate::refcheck::FieldLabel("coordination receipt request ref"))?;
    crate::refcheck::validate_optional_ref(input.raft_receipt_ref, "coordination receipt raft ref")?;
    crate::refcheck::validate_optional_ref(input.token_ref, "coordination receipt token ref")?;
    crate::refcheck::validate_ref(input.state_ref, crate::refcheck::FieldLabel("coordination receipt state ref"))?;
    validate_receipt_transition(
        ReceiptTransitionContext {
            decision: input.decision,
            state_ref: input.state_ref,
        },
        input.transition,
    )?;
    crate::refcheck::validate_refs(input.dataspace_assertion_refs, "coordination receipt assertion ref")?;
    debug_assert!(!input.decision.is_empty());
    debug_assert!(!input.service.is_empty());
    let label = "coordination receipt diagnostics";
    Ok(molten_preserves_core::bounded::ensure_count_at_most(
        input.diagnostics.len(),
        crate::vocab::MAX_COORDINATION_DIAGNOSTICS,
        label,
    )?)
}

// r[impl molten.coordination.read_consistency_modes]
// r[impl molten.coordination_state_machine_proof.transition_receipt_binding]
pub fn control_receipt_value(
    input: ReceiptValueInput<'_>,
) -> crate::denial::Result<molten_preserves_core::model::PackedValue> {
    validate_receipt_input(&input)?;
    debug_assert!(!input.request_ref.is_empty());
    debug_assert!(!input.state_ref.is_empty());
    Ok(molten_preserves_core::build::record("coordination-receipt-v2", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::COORDINATION_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(input.decision)]),
        molten_preserves_core::build::record("service", vec![molten_preserves_core::build::string(input.service)]),
        molten_preserves_core::build::record("operation", vec![molten_preserves_core::build::string(input.operation)]),
        molten_preserves_core::build::record("read-consistency", vec![molten_preserves_core::build::string(
            input.read_consistency_mode,
        )]),
        molten_preserves_core::build::record("request", vec![molten_preserves_core::build::string(input.request_ref)]),
        molten_preserves_core::build::record("raft", vec![crate::values::optional_ref_value(input.raft_receipt_ref)]),
        molten_preserves_core::build::record("token", vec![crate::values::optional_ref_value(input.token_ref)]),
        molten_preserves_core::build::record("state", vec![molten_preserves_core::build::string(input.state_ref)]),
        shift::control_transition_value(input.transition)?,
        molten_preserves_core::build::record("dataspace", vec![crate::values::strings_sequence(
            input.dataspace_assertion_refs,
        )]),
        molten_preserves_core::build::record("diagnostics", vec![crate::values::strings_sequence(input.diagnostics)]),
        crate::values::checks_value(input.checks),
    ]))
}

pub fn parse_control_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::denial::Result<ControlReceipt> {
    let fields = crate::values::simple_record(value, "coordination-receipt-v2", COORDINATION_RECEIPT_FIELD_COUNT)?;
    crate::values::require_schema(
        &fields[0],
        molten_preserves_core::schema::COORDINATION_RECEIPT_SCHEMA,
        crate::refcheck::FieldLabel("coordination receipt schema"),
    )?;
    let decision = crate::values::record_string(&fields[1], "decision")?;
    let service = crate::values::record_string(&fields[2], "service")?;
    let operation = crate::values::record_string(&fields[3], "operation")?;
    let read_consistency_mode = crate::values::record_string(&fields[4], "read-consistency")?;
    let request_ref = crate::values::record_ref(&fields[5], "request")?;
    let raft_receipt_ref = crate::values::record_optional_ref(&fields[6], "raft")?;
    let token_ref = crate::values::record_optional_ref(&fields[7], "token")?;
    let state_ref = crate::values::record_ref(&fields[8], "state")?;
    let transition = shift::parse_control_transition(&fields[9])?;
    let dataspace_assertion_refs = crate::values::record_ref_sequence(&fields[10], "dataspace")?;
    let diagnostics = crate::values::record_string_sequence(&fields[11], "diagnostics")?;
    crate::checks::validate_read_consistency_mode(&read_consistency_mode)?;
    validate_receipt_transition(
        ReceiptTransitionContext {
            decision: &decision,
            state_ref: &state_ref,
        },
        transition.as_input(),
    )?;
    crate::values::require_check(
        &crate::values::parse_checks(&fields[12])?,
        "coordination-request-bound",
        crate::refcheck::FieldLabel("coordination receipt"),
    )?;
    debug_assert_eq!(u64::try_from(fields.len()).ok(), Some(COORDINATION_RECEIPT_FIELD_COUNT));
    debug_assert!(!read_consistency_mode.is_empty());
    Ok(ControlReceipt {
        receipt_ref: crate::values::canonical_hash(value),
        decision,
        service,
        operation,
        read_consistency_mode,
        request_ref,
        raft_receipt_ref,
        token_ref,
        state_ref,
        transition_kind: transition.kind,
        before_state_ref: transition.before_state_ref,
        after_state_ref: transition.after_state_ref,
        preserved_state_ref: transition.preserved_state_ref,
        output_refs: transition.output_refs,
        control_plane_intent_ref: transition.control_plane_intent_ref,
        prior_receipt_ref: transition.prior_receipt_ref,
        dataspace_assertion_refs,
        diagnostics,
        value: value.clone(),
    })
}
