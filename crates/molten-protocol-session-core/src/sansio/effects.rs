//! Releases a decided transition's outputs to the shell only after every gate it needs admitted
//! them, and binds the transition, drain decision, and effect refs into a replay fixture.

use super::decide::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

type Value = molten_preserves_core::model::PackedValue;
type Result<T, E = crate::denial::KernelError> = crate::denial::Result<T, E>;
type ShellDrainDecision = super::model::ShellDrainDecision;
type ShellDrainInput = super::model::ShellDrainInput;

const SANS_IO_SHELL_DRAIN_SCHEMA: &str = "molten.runtime-patterns.sans-io-shell-drain.v1";
const SANS_IO_REPLAY_SCHEMA: &str = "molten.runtime-patterns.sans-io-replay-fixture.v1";

// r[impl molten.runtime_patterns.sans_io_shell_adapter]
pub fn drain_shell_outputs_after_gates(input: &ShellDrainInput) -> Result<ShellDrainDecision> {
    validate_refs(&input.transport_admission_refs, "sans-io transport admission ref")?;
    validate_refs(&input.authority_admission_refs, "sans-io authority admission ref")?;
    validate_refs(&input.policy_admission_refs, "sans-io policy admission ref")?;
    validate_refs(&input.resource_admission_refs, "sans-io resource admission ref")?;
    validate_refs(&input.replay_admission_refs, "sans-io replay admission ref")?;
    let mut diagnostics = drain_diagnostics(input);
    diagnostics.sort();
    diagnostics.dedup();
    let decision = if diagnostics.is_empty() {
        super::DECISION_PASS
    } else {
        super::DECISION_DENY
    };
    let value = record("sans-io-shell-drain-v1", vec![
        molten_preserves_core::build::string(SANS_IO_SHELL_DRAIN_SCHEMA),
        field_string(molten_preserves_core::view::FieldLabel("decision"), decision),
        field_string(molten_preserves_core::view::FieldLabel("transition"), &input.transition.transition_ref),
        field_sequence("transport", ref_values(&input.transport_admission_refs)?),
        field_sequence("authority", ref_values(&input.authority_admission_refs)?),
        field_sequence("policy", ref_values(&input.policy_admission_refs)?),
        field_sequence("resource", ref_values(&input.resource_admission_refs)?),
        field_sequence("replay", ref_values(&input.replay_admission_refs)?),
        field_sequence("diagnostics", string_values(&diagnostics)?),
    ]);
    debug_assert_eq!(decision == super::DECISION_PASS, diagnostics.is_empty());
    debug_assert!(!input.transition.transition_ref.is_empty());
    Ok(ShellDrainDecision {
        decision: decision.to_string(),
        diagnostics,
        decision_ref: molten_preserves_core::build::canonical_hash(&value),
        value,
    })
}

fn drain_diagnostics(input: &ShellDrainInput) -> Vec<String> {
    let transition = &input.transition;
    let has_effects = !transition.effect_intent_refs.is_empty();
    let missing = [
        (input.speculative_mutation_observed, "pre-admission-shell-mutation"),
        (transition.decision != super::DECISION_PASS, "core-transition-denied-no-shell-effects"),
        (
            !transition.outbound_envelope_refs.is_empty() && input.transport_admission_refs.is_empty(),
            "missing-transport-admission-for-envelope",
        ),
        (has_effects && input.resource_admission_refs.is_empty(), "missing-resource-admission-for-effect"),
        (has_effects && input.policy_admission_refs.is_empty(), "missing-policy-admission-for-effect"),
        (has_effects && input.replay_admission_refs.is_empty(), "missing-replay-admission-for-effect"),
    ];
    let diagnostics: Vec<String> = missing
        .iter()
        .filter(|(is_missing, _)| *is_missing)
        .map(|(_, diagnostic)| (*diagnostic).to_string())
        .collect();
    debug_assert!(diagnostics.len() <= missing.len());
    debug_assert!(!input.speculative_mutation_observed || !diagnostics.is_empty());
    diagnostics
}

// r[impl molten.runtime_patterns.sans_io_replay_binding]
pub fn replay_fixture_value(
    input: &super::model::Input,
    transition: &super::model::Transition,
    shell_decision: &ShellDrainDecision,
) -> Result<Value> {
    Ok(record("sans-io-replay-fixture-v1", vec![
        molten_preserves_core::build::string(SANS_IO_REPLAY_SCHEMA),
        field_string(molten_preserves_core::view::FieldLabel("protocol"), &input.state.protocol_id),
        field_string(molten_preserves_core::view::FieldLabel("message"), &input.event.message_ref),
        field_string(molten_preserves_core::view::FieldLabel("before-state"), &transition.before_state_ref),
        field_string(molten_preserves_core::view::FieldLabel("after-state"), &transition.after_state_ref),
        field_string(molten_preserves_core::view::FieldLabel("transition"), &transition.transition_ref),
        field_string(molten_preserves_core::view::FieldLabel("shell-drain"), &shell_decision.decision_ref),
        field_sequence("outbound", ref_values(&transition.outbound_envelope_refs)?),
        field_sequence("effects", ref_values(&transition.effect_intent_refs)?),
        field_sequence("effect-responses", ref_values(&input.facts.effect_response_refs)?),
    ]))
}
