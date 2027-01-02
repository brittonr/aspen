//! Runtime events: the canonical trace a turn emits.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use super::records::*;
use super::*;
use crate::datum::*;
use crate::ingress::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RuntimeEvent {
    MessageDelivered {
        from: String,
        to: String,
        body: RuntimeValue,
    },
    ObserveRegistered {
        actor: String,
        pattern: RuntimeValue,
    },
    AssertionObserved {
        observer: String,
        owner: String,
        value: RuntimeValue,
    },
    AssertionCommitted {
        actor: String,
        value: RuntimeValue,
    },
    AssertionRetracted {
        actor: String,
        value: RuntimeValue,
    },
    AssertionRetractionObserved {
        observer: String,
        owner: String,
        value: RuntimeValue,
    },
    FacetCreated {
        facet_id: String,
        actor: String,
        parent: Option<String>,
    },
    FacetStopped {
        facet_id: String,
    },
    FacetStopHandlerRan {
        facet_id: String,
        handler_ref: String,
    },
    EffectRequest {
        effect: RuntimeEffect,
        actor: String,
        sequence: u64,
        upper: Option<u64>,
    },
    EffectResponse {
        effect: RuntimeEffect,
        actor: String,
        sequence: u64,
        upper: Option<u64>,
        value: u64,
    },
    AdmissionDecision {
        request: GateRequest,
        decision: GateDecision,
    },
    TurnRolledBack {
        actor: String,
        reason: String,
    },
    TurnCommitted {
        actor: String,
        cause: RuntimeTurnCause,
        event_refs: Vec<String>,
    },
}

struct PairValueRecord<'a> {
    label: &'a str,
    first: &'a str,
    second: &'a str,
    value: &'a RuntimeValue,
}

/// `<{label} first second value <value-ref "blake3:...">>`.
fn pair_value(input: PairValueRecord<'_>) -> PackedValue {
    record(input.label, vec![
        string(input.first),
        string(input.second),
        input.value.as_packed().clone(),
        value_ref_record("value-ref", input.value),
    ])
}

// r[impl molten.runtime_spine.canonical_content_refs.runtime_values]
impl RuntimeEvent {
    pub fn to_value(&self) -> PackedValue {
        match self {
            RuntimeEvent::MessageDelivered { from, to, body } => record("runtime-event-message-delivered-v1", vec![
                string(from),
                string(to),
                body.as_packed().clone(),
                value_ref_record("body-ref", body),
            ]),
            RuntimeEvent::ObserveRegistered { actor, pattern } => actor_value(ActorValueRecord {
                label: "runtime-event-observe-registered-v1",
                actor,
                value: pattern,
                ref_label: "pattern-ref",
            }),
            RuntimeEvent::AssertionObserved { observer, owner, value } => pair_value(PairValueRecord {
                label: "runtime-event-assertion-observed-v1",
                first: observer,
                second: owner,
                value,
            }),
            RuntimeEvent::AssertionCommitted { actor, value } => actor_value(ActorValueRecord {
                label: "runtime-event-assertion-committed-v1",
                actor,
                value,
                ref_label: "value-ref",
            }),
            RuntimeEvent::AssertionRetracted { actor, value } => actor_value(ActorValueRecord {
                label: "runtime-event-assertion-retracted-v1",
                actor,
                value,
                ref_label: "value-ref",
            }),
            RuntimeEvent::AssertionRetractionObserved { observer, owner, value } => pair_value(PairValueRecord {
                label: "runtime-event-assertion-retraction-observed-v1",
                first: observer,
                second: owner,
                value,
            }),
            other => lifecycle_value(other),
        }
    }

    pub fn event_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    /// Project a committed turn event into a deterministic causal index entry.
    // r[impl molten.runtime_spine.causal_index_and_live_capsule_capture]
    pub fn causal_turn_entry(&self) -> Option<CausalTurnEntry> {
        let RuntimeEvent::TurnCommitted {
            actor,
            cause,
            event_refs,
        } = self
        else {
            return None;
        };
        Some(CausalTurnEntry {
            turn_ref: self.event_ref(),
            actor: actor.clone(),
            cause_kind: cause.as_str().to_string(),
            actor_incarnation: cause.actor_incarnation().cloned(),
            causal_parent_ref: cause.causal_parent_ref(),
            event_refs: event_refs.clone(),
        })
    }
}

/// The facet, effect, admission and turn-boundary records.
fn lifecycle_value(event: &RuntimeEvent) -> PackedValue {
    match event {
        RuntimeEvent::FacetCreated {
            facet_id,
            actor,
            parent,
        } => record("runtime-event-facet-created-v1", vec![
            string(facet_id),
            string(actor),
            string(parent.as_deref().unwrap_or("")),
        ]),
        RuntimeEvent::FacetStopped { facet_id } => record("runtime-event-facet-stopped-v1", vec![string(facet_id)]),
        RuntimeEvent::FacetStopHandlerRan { facet_id, handler_ref } => {
            record("runtime-event-facet-stop-handler-ran-v1", vec![string(facet_id), string(handler_ref)])
        }
        RuntimeEvent::AdmissionDecision { request, decision } => record("runtime-event-admission-decision-v1", vec![
            admission_request_ref_value(request),
            record("decision", vec![string(decision.status()), string(decision.reason())]),
        ]),
        RuntimeEvent::TurnRolledBack { actor, reason } => {
            record("runtime-event-turn-rolled-back-v1", vec![string(actor), string(reason)])
        }
        RuntimeEvent::TurnCommitted {
            actor,
            cause,
            event_refs,
        } => turn_committed_value(actor, cause, event_refs),
        RuntimeEvent::EffectRequest {
            effect,
            actor,
            sequence,
            upper,
        } => effect_value(EffectRecord {
            name: "runtime-event-effect-request-v1",
            effect,
            actor,
            sequence: *sequence,
            upper: *upper,
            value: None,
        }),
        RuntimeEvent::EffectResponse {
            effect,
            actor,
            sequence,
            upper,
            value,
        } => effect_value(EffectRecord {
            name: "runtime-event-effect-response-v1",
            effect,
            actor,
            sequence: *sequence,
            upper: *upper,
            value: Some(*value),
        }),
        RuntimeEvent::MessageDelivered { .. }
        | RuntimeEvent::ObserveRegistered { .. }
        | RuntimeEvent::AssertionObserved { .. }
        | RuntimeEvent::AssertionCommitted { .. }
        | RuntimeEvent::AssertionRetracted { .. }
        | RuntimeEvent::AssertionRetractionObserved { .. } => event.to_value(),
    }
}

struct EffectRecord<'a> {
    name: &'static str,
    effect: &'a RuntimeEffect,
    actor: &'a str,
    sequence: u64,
    upper: Option<u64>,
    value: Option<u64>,
}

fn turn_committed_value(actor: &str, cause: &RuntimeTurnCause, event_refs: &[String]) -> PackedValue {
    let mut fields = vec![
        string(actor),
        cause.to_value(),
        record("event-refs", vec![refs_sequence(event_refs)]),
    ];
    if let Some(incarnation) = cause.actor_incarnation() {
        fields.push(incarnation.to_value());
    }
    if let Some(parent_ref) = cause.causal_parent_ref() {
        fields.push(parent_ref.to_value());
    }
    record("runtime-event-turn-committed-v1", fields)
}

/// The effect request and response records, which carry `upper` and `value` only when present.
fn effect_value(input: EffectRecord<'_>) -> PackedValue {
    let mut fields = vec![
        string(input.effect.as_str()),
        string(input.actor),
        u64_value(input.sequence),
    ];
    fields.extend(input.upper.map(u64_value));
    fields.extend(input.value.map(u64_value));
    record(input.name, fields)
}

fn admission_request_ref_value(request: &GateRequest) -> PackedValue {
    let mut fields = vec![string(&request.actor), string(request.action.as_str())];
    if let Some(target) = request.target.as_ref() {
        fields.push(record("target", vec![string(target)]));
    }
    if let Some(value) = request.value.as_ref() {
        fields.push(value_ref_record("value-ref", value));
    }
    if let Some(upper) = request.upper {
        fields.push(record("upper", vec![u64_value(upper)]));
    }
    record("runtime-admission-request-ref-v1", fields)
}
