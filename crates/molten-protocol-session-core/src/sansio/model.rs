//! The explicit inputs of one sans-I/O protocol transition.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub protocol_id: String,
    pub phase: String,
    pub state_ref: String,
    pub sequence: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub event_kind: String,
    pub message_ref: String,
    pub freshness_ref: String,
    pub sequence: u64,
    pub requires_authority: bool,
    pub requires_policy: bool,
    pub requires_replay: bool,
    pub malformed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub limit_profile_ref: String,
    pub authority_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub replay_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub effect_response_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Input {
    pub state: State,
    pub event: Event,
    pub facts: Facts,
}

/// One decided transition: the decision, its state refs, the outputs a pass emits, and the
/// canonical receipt facts whose identity is the transition ref.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transition {
    pub decision: String,
    pub before_state_ref: String,
    pub after_state_ref: String,
    pub state_delta_ref: Option<String>,
    pub outbound_envelope_refs: Vec<String>,
    pub effect_intent_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub receipt_facts_value: molten_preserves_core::model::PackedValue,
    pub transition_ref: String,
}

/// A decided transition and the shell admissions gathered before any of its effects runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellDrainInput {
    pub transition: Transition,
    pub transport_admission_refs: Vec<String>,
    pub authority_admission_refs: Vec<String>,
    pub policy_admission_refs: Vec<String>,
    pub resource_admission_refs: Vec<String>,
    pub replay_admission_refs: Vec<String>,
    pub speculative_mutation_observed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellDrainDecision {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub value: molten_preserves_core::model::PackedValue,
    pub decision_ref: String,
}
