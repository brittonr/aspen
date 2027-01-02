//! The transition a coordination receipt binds: its kind and the before, after, or preserved state.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub const TRANSITION_KIND_ADVANCE: &str = "advance";
pub const TRANSITION_KIND_DENY_PRESERVE: &str = "deny-preserve";
pub const TRANSITION_KIND_DUPLICATE_REPLAY: &str = "duplicate-replay";
pub const TRANSITION_KIND_CONFLICTING_DUPLICATE: &str = "conflicting-duplicate-deny";
pub const TRANSITION_KIND_READ_OBSERVE: &str = "read-observe";

const COORDINATION_TRANSITION_FIELD_COUNT: u64 = 8;

#[derive(Debug, Clone, Copy)]
pub struct ReceiptTransitionInput<'a> {
    pub kind: &'a str,
    pub before_state_ref: &'a str,
    pub after_state_ref: Option<&'a str>,
    pub preserved_state_ref: Option<&'a str>,
    pub output_refs: &'a [String],
    pub control_plane_intent_ref: Option<&'a str>,
    pub prior_receipt_ref: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedReceiptTransition {
    pub(crate) kind: String,
    pub(crate) before_state_ref: String,
    pub(crate) after_state_ref: Option<String>,
    pub(crate) preserved_state_ref: Option<String>,
    pub(crate) output_refs: Vec<String>,
    pub(crate) control_plane_intent_ref: Option<String>,
    pub(crate) prior_receipt_ref: Option<String>,
}

impl ParsedReceiptTransition {
    pub(crate) fn as_input(&self) -> ReceiptTransitionInput<'_> {
        ReceiptTransitionInput {
            kind: &self.kind,
            before_state_ref: &self.before_state_ref,
            after_state_ref: self.after_state_ref.as_deref(),
            preserved_state_ref: self.preserved_state_ref.as_deref(),
            output_refs: &self.output_refs,
            control_plane_intent_ref: self.control_plane_intent_ref.as_deref(),
            prior_receipt_ref: self.prior_receipt_ref.as_deref(),
        }
    }
}

pub fn validate_transition_kind(value: &str) -> crate::denial::Result<()> {
    match value {
        TRANSITION_KIND_ADVANCE
        | TRANSITION_KIND_DENY_PRESERVE
        | TRANSITION_KIND_DUPLICATE_REPLAY
        | TRANSITION_KIND_CONFLICTING_DUPLICATE
        | TRANSITION_KIND_READ_OBSERVE => Ok(()),
        _ => Err(invalid!("unsupported coordination transition kind {value}")),
    }
}

fn validate_transition_refs(input: ReceiptTransitionInput<'_>) -> crate::denial::Result<()> {
    validate_transition_kind(input.kind)?;
    crate::refcheck::validate_ref(
        input.before_state_ref,
        crate::refcheck::FieldLabel("coordination transition before state ref"),
    )?;
    crate::refcheck::validate_optional_ref(input.after_state_ref, "coordination transition after state ref")?;
    crate::refcheck::validate_optional_ref(input.preserved_state_ref, "coordination transition preserved state ref")?;
    crate::refcheck::validate_refs(input.output_refs, "coordination transition output ref")?;
    crate::refcheck::validate_optional_ref(
        input.control_plane_intent_ref,
        "coordination transition control-plane intent ref",
    )?;
    crate::refcheck::validate_optional_ref(input.prior_receipt_ref, "coordination transition prior receipt ref")
}

pub(crate) fn control_transition_value(
    input: ReceiptTransitionInput<'_>,
) -> crate::denial::Result<molten_preserves_core::model::PackedValue> {
    validate_transition_refs(input)?;
    debug_assert!(!input.kind.is_empty());
    debug_assert!(!input.before_state_ref.is_empty());
    Ok(molten_preserves_core::build::record("transition", vec![
        molten_preserves_core::build::record("kind", vec![molten_preserves_core::build::string(input.kind)]),
        molten_preserves_core::build::record("before-state", vec![molten_preserves_core::build::string(
            input.before_state_ref,
        )]),
        molten_preserves_core::build::record("after-state", vec![crate::values::optional_ref_value(
            input.after_state_ref,
        )]),
        molten_preserves_core::build::record("preserved-state", vec![crate::values::optional_ref_value(
            input.preserved_state_ref,
        )]),
        molten_preserves_core::build::record("outputs", vec![crate::values::strings_sequence(input.output_refs)]),
        molten_preserves_core::build::record("control-plane-intent", vec![crate::values::optional_ref_value(
            input.control_plane_intent_ref,
        )]),
        molten_preserves_core::build::record("prior-receipt", vec![crate::values::optional_ref_value(
            input.prior_receipt_ref,
        )]),
        crate::values::checks_value(&[("transition-state-bound", "pass")]),
    ]))
}

pub(crate) fn parse_control_transition(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::denial::Result<ParsedReceiptTransition> {
    let fields = crate::values::simple_record(value, "transition", COORDINATION_TRANSITION_FIELD_COUNT)?;
    let kind = crate::values::record_string(&fields[0], "kind")?;
    validate_transition_kind(&kind)?;
    let transition = ParsedReceiptTransition {
        kind,
        before_state_ref: crate::values::record_ref(&fields[1], "before-state")?,
        after_state_ref: crate::values::record_optional_ref(&fields[2], "after-state")?,
        preserved_state_ref: crate::values::record_optional_ref(&fields[3], "preserved-state")?,
        output_refs: crate::values::record_ref_sequence(&fields[4], "outputs")?,
        control_plane_intent_ref: crate::values::record_optional_ref(&fields[5], "control-plane-intent")?,
        prior_receipt_ref: crate::values::record_optional_ref(&fields[6], "prior-receipt")?,
    };
    crate::values::require_check(
        &crate::values::parse_checks(&fields[7])?,
        "transition-state-bound",
        crate::refcheck::FieldLabel("coordination transition"),
    )?;
    debug_assert_eq!(u64::try_from(fields.len()).ok(), Some(COORDINATION_TRANSITION_FIELD_COUNT));
    debug_assert!(!transition.kind.is_empty());
    Ok(transition)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReceiptTransitionContext<'a> {
    pub decision: &'a str,
    pub state_ref: &'a str,
}

/// A receipt's decision, state, and transition must agree: an advance binds its after-state, a
/// denial or replay binds the preserved state it leaves unchanged.
pub fn validate_receipt_transition(
    context: ReceiptTransitionContext<'_>,
    transition: ReceiptTransitionInput<'_>,
) -> crate::denial::Result<()> {
    validate_transition_refs(transition)?;
    match transition.kind {
        TRANSITION_KIND_ADVANCE => validate_advance_transition(context, transition),
        TRANSITION_KIND_DENY_PRESERVE | TRANSITION_KIND_CONFLICTING_DUPLICATE => {
            validate_preserved_transition(context, transition)
        }
        TRANSITION_KIND_DUPLICATE_REPLAY | TRANSITION_KIND_READ_OBSERVE => {
            validate_no_advance_transition(context.state_ref, transition)
        }
        _ => Err(crate::denial::ControlError::Denied("unsupported coordination transition kind")),
    }
}

fn validate_advance_transition(
    context: ReceiptTransitionContext<'_>,
    transition: ReceiptTransitionInput<'_>,
) -> crate::denial::Result<()> {
    if context.decision != "pass" {
        return Err(crate::denial::ControlError::Denied("advance transition requires pass decision"));
    }
    if transition.after_state_ref != Some(context.state_ref) || transition.preserved_state_ref.is_some() {
        return Err(crate::denial::ControlError::Denied("advance transition must bind after-state as receipt state"));
    }
    if transition.control_plane_intent_ref.is_none() {
        return Err(crate::denial::ControlError::Denied("advance transition must bind control-plane intent"));
    }
    Ok(())
}

fn validate_preserved_transition(
    context: ReceiptTransitionContext<'_>,
    transition: ReceiptTransitionInput<'_>,
) -> crate::denial::Result<()> {
    if context.decision != "deny" {
        return Err(crate::denial::ControlError::Denied("preserved transition requires deny decision"));
    }
    validate_no_advance_transition(context.state_ref, transition)
}

fn validate_no_advance_transition(
    state_ref: &str,
    transition: ReceiptTransitionInput<'_>,
) -> crate::denial::Result<()> {
    if transition.after_state_ref.is_some() || transition.preserved_state_ref != Some(state_ref) {
        return Err(crate::denial::ControlError::Denied(
            "no-advance transition must bind preserved-state as receipt state",
        ));
    }
    Ok(())
}
