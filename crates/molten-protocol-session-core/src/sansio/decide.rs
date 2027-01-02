//! Decides one sans-I/O transition and binds it into canonical receipt facts.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
type Value = molten_preserves_core::model::PackedValue;
type KernelError = crate::denial::KernelError;
type Result<T, E = KernelError> = crate::denial::Result<T, E>;
type Input = super::model::Input;
type Transition = super::model::Transition;

const SANS_IO_TRANSITION_SCHEMA: &str = "molten.runtime-patterns.sans-io-transition.v1";

struct FactsInput<'a> {
    decision: &'a str,
    input: &'a Input,
    after_state_ref: &'a str,
    state_delta_ref: Option<&'a str>,
    outbound_envelope_refs: &'a [String],
    effect_intent_refs: &'a [String],
    diagnostics: &'a [String],
}

/// Decides `input` from its explicit state, event, and facts alone; a pass emits the state
/// delta, outbound envelope, and effect intent refs, a denial emits none.
// r[impl molten.runtime_patterns.sans_io_protocol_core]
// r[impl molten.runtime_patterns.sans_io_explicit_inputs]
// r[impl molten.runtime_patterns.sans_io_transition_outputs]
pub fn evaluate_transition(input: &Input) -> Result<Transition> {
    validate_input(input)?;
    let mut diagnostics = super::screen::transition_diagnostics(input);
    diagnostics.sort();
    diagnostics.dedup();
    ensure_diagnostic_bound(diagnostics.len())?;
    let is_pass = diagnostics.is_empty();
    let decision = if is_pass {
        super::DECISION_PASS
    } else {
        super::DECISION_DENY
    };
    let state_delta_ref = is_pass.then(|| state_delta_ref(input));
    let after_state_ref = state_delta_ref.clone().unwrap_or_else(|| input.state.state_ref.clone());
    let outbound_envelope_refs = if is_pass && input.event.event_kind == super::EVENT_MESSAGE {
        vec![output_ref(
            molten_preserves_core::view::FieldLabel("outbound-envelope"),
            &input.event.message_ref,
        )]
    } else {
        Vec::new()
    };
    let effect_intent_refs = if is_pass && input.event.event_kind != super::EVENT_CLOSE {
        vec![output_ref(
            molten_preserves_core::view::FieldLabel("effect-intent"),
            &input.event.message_ref,
        )]
    } else {
        Vec::new()
    };
    molten_preserves_core::bounded::ensure_count_at_most(
        outbound_envelope_refs.len(),
        super::MAX_OUTPUTS,
        "sans-io outbound envelopes",
    )?;
    molten_preserves_core::bounded::ensure_count_at_most(
        effect_intent_refs.len(),
        super::MAX_OUTPUTS,
        "sans-io effect intents",
    )?;
    let receipt_facts_value = receipt_facts_value(FactsInput {
        decision,
        input,
        after_state_ref: &after_state_ref,
        state_delta_ref: state_delta_ref.as_deref(),
        outbound_envelope_refs: &outbound_envelope_refs,
        effect_intent_refs: &effect_intent_refs,
        diagnostics: &diagnostics,
    })?;
    debug_assert_eq!(is_pass, state_delta_ref.is_some());
    debug_assert!(is_pass || (outbound_envelope_refs.is_empty() && effect_intent_refs.is_empty()));
    Ok(Transition {
        decision: decision.to_string(),
        before_state_ref: input.state.state_ref.clone(),
        after_state_ref,
        state_delta_ref,
        outbound_envelope_refs,
        effect_intent_refs,
        diagnostics,
        transition_ref: molten_preserves_core::build::canonical_hash(&receipt_facts_value),
        receipt_facts_value,
    })
}

fn validate_input(input: &Input) -> Result<()> {
    super::screen::validate_text(molten_preserves_core::view::FieldLabel("protocol id"), &input.state.protocol_id)?;
    super::screen::validate_phase(&input.state.phase)?;
    validate_ref(&input.state.state_ref, molten_preserves_core::view::FieldLabel("protocol state ref"))?;
    super::screen::validate_event_kind(&input.event.event_kind)?;
    validate_ref(&input.event.message_ref, molten_preserves_core::view::FieldLabel("protocol message ref"))?;
    validate_ref(&input.event.freshness_ref, molten_preserves_core::view::FieldLabel("protocol freshness ref"))?;
    validate_ref(
        &input.facts.limit_profile_ref,
        molten_preserves_core::view::FieldLabel("protocol limit profile ref"),
    )?;
    validate_refs(&input.facts.authority_refs, "protocol authority ref")?;
    validate_refs(&input.facts.policy_refs, "protocol policy ref")?;
    validate_refs(&input.facts.replay_refs, "protocol replay ref")?;
    validate_refs(&input.facts.resource_refs, "protocol resource ref")?;
    validate_refs(&input.facts.effect_response_refs, "protocol effect response ref")
}

fn state_delta_ref(input: &Input) -> String {
    let value = record("sans-io-state-delta-v1", vec![
        field_string(molten_preserves_core::view::FieldLabel("protocol"), &input.state.protocol_id),
        field_string(molten_preserves_core::view::FieldLabel("before"), &input.state.state_ref),
        field_string(molten_preserves_core::view::FieldLabel("phase"), super::screen::next_phase(input)),
        field_string(molten_preserves_core::view::FieldLabel("sequence"), &input.event.sequence.to_string()),
        field_string(molten_preserves_core::view::FieldLabel("message"), &input.event.message_ref),
    ]);
    molten_preserves_core::build::canonical_hash(&value)
}

fn output_ref(kind: molten_preserves_core::view::FieldLabel<'_>, message_ref: &str) -> String {
    let value = record("sans-io-output-descriptor-v1", vec![
        field_string(molten_preserves_core::view::FieldLabel("kind"), kind.as_str()),
        field_string(molten_preserves_core::view::FieldLabel("message"), message_ref),
    ]);
    molten_preserves_core::build::canonical_hash(&value)
}

fn receipt_facts_value(input: FactsInput<'_>) -> Result<Value> {
    let facts = &input.input.facts;
    debug_assert!(!input.decision.is_empty());
    debug_assert!(!input.after_state_ref.is_empty());
    Ok(record("sans-io-protocol-transition-v1", vec![
        molten_preserves_core::build::string(SANS_IO_TRANSITION_SCHEMA),
        field_string(molten_preserves_core::view::FieldLabel("decision"), input.decision),
        field_string(molten_preserves_core::view::FieldLabel("protocol"), &input.input.state.protocol_id),
        field_string(molten_preserves_core::view::FieldLabel("event"), &input.input.event.event_kind),
        field_string(molten_preserves_core::view::FieldLabel("message"), &input.input.event.message_ref),
        field_string(molten_preserves_core::view::FieldLabel("freshness"), &input.input.event.freshness_ref),
        field_string(molten_preserves_core::view::FieldLabel("before-state"), &input.input.state.state_ref),
        field_string(molten_preserves_core::view::FieldLabel("after-state"), input.after_state_ref),
        field_string(molten_preserves_core::view::FieldLabel("state-delta"), input.state_delta_ref.unwrap_or("none")),
        field_string(molten_preserves_core::view::FieldLabel("limit-profile"), &facts.limit_profile_ref),
        field_sequence("authority", ref_values(&facts.authority_refs)?),
        field_sequence("policy", ref_values(&facts.policy_refs)?),
        field_sequence("replay", ref_values(&facts.replay_refs)?),
        field_sequence("resource", ref_values(&facts.resource_refs)?),
        field_sequence("outbound", ref_values(input.outbound_envelope_refs)?),
        field_sequence("effects", ref_values(input.effect_intent_refs)?),
        field_sequence("effect-responses", ref_values(&facts.effect_response_refs)?),
        field_sequence("diagnostics", string_values(input.diagnostics)?),
    ]))
}

pub(super) fn validate_refs(refs: &[String], label: &str) -> Result<()> {
    molten_preserves_core::bounded::ensure_count_at_most(refs.len(), super::MAX_OUTPUTS, label)?;
    let field_label = molten_preserves_core::view::FieldLabel(label);
    for reference in refs {
        validate_ref(reference, field_label)?;
    }
    Ok(())
}

fn validate_ref(reference: &str, label: molten_preserves_core::view::FieldLabel<'_>) -> Result<()> {
    molten_preserves_core::identity::validate_ref(reference).map_err(|issue| {
        KernelError::artifact(format!(
            "invalid {} {reference}: {}",
            label.as_str(),
            crate::rules::ref_issue(reference, issue).rendered()
        ))
    })
}

pub(super) fn record(label: &str, fields: Vec<Value>) -> Value {
    molten_preserves_core::build::record(label, fields)
}

pub(super) fn field_string(label: molten_preserves_core::view::FieldLabel<'_>, value: &str) -> Value {
    record(label.as_str(), vec![molten_preserves_core::build::string(value)])
}

pub(super) fn field_sequence(label: &str, values: Vec<Value>) -> Value {
    record(label, vec![molten_preserves_core::build::sequence(values)])
}

pub(super) fn ref_values(refs: &[String]) -> Result<Vec<Value>> {
    validate_refs(refs, "sans-io ref")?;
    Ok(refs.iter().map(molten_preserves_core::build::string).collect())
}

pub(super) fn string_values(values: &[String]) -> Result<Vec<Value>> {
    ensure_diagnostic_bound(values.len())?;
    Ok(values.iter().map(molten_preserves_core::build::string).collect())
}

fn ensure_diagnostic_bound(count: usize) -> Result<()> {
    Ok(molten_preserves_core::bounded::ensure_count_at_most(
        count,
        super::MAX_DIAGNOSTICS,
        "sans-io protocol diagnostics",
    )?)
}
