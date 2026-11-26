//! Runtime steps: the inputs a turn stages.

use molten_preserves_core::build::canonical_hash;
use molten_preserves_core::build::record;
use molten_preserves_core::build::string;
use molten_preserves_core::build::u64_value;
use molten_preserves_core::model::PackedValue;

use super::records::value_ref_record;
use crate::value::RuntimeValue;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeStep {
    Send {
        from: String,
        to: String,
        body: RuntimeValue,
    },
    Observe {
        actor: String,
        pattern: RuntimeValue,
    },
    Assert {
        actor: String,
        value: RuntimeValue,
    },
    Retract {
        actor: String,
        value: RuntimeValue,
    },
    Clock {
        actor: String,
    },
    Random {
        actor: String,
        upper: u64,
    },
}

/// `<{label} actor value <{ref_label} "blake3:...">>`.
fn actor_value(label: &str, actor: &str, value: &RuntimeValue, ref_label: &str) -> PackedValue {
    record(label, vec![
        string(actor),
        value.as_packed().clone(),
        value_ref_record(ref_label, value),
    ])
}

impl RuntimeStep {
    pub fn to_value(&self) -> PackedValue {
        match self {
            RuntimeStep::Send { from, to, body } => record("runtime-step-send-v1", vec![
                string(from),
                string(to),
                body.as_packed().clone(),
                value_ref_record("body-ref", body),
            ]),
            RuntimeStep::Observe { actor, pattern } => {
                actor_value("runtime-step-observe-v1", actor, pattern, "pattern-ref")
            }
            RuntimeStep::Assert { actor, value } => actor_value("runtime-step-assert-v1", actor, value, "value-ref"),
            RuntimeStep::Retract { actor, value } => actor_value("runtime-step-retract-v1", actor, value, "value-ref"),
            RuntimeStep::Clock { actor } => record("runtime-step-clock-v1", vec![string(actor)]),
            RuntimeStep::Random { actor, upper } => {
                record("runtime-step-random-v1", vec![string(actor), u64_value(*upper)])
            }
        }
    }

    pub fn step_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    pub fn actor_ids(&self) -> Vec<&str> {
        match self {
            RuntimeStep::Send { from, to, .. } => vec![from.as_str(), to.as_str()],
            RuntimeStep::Observe { actor, .. }
            | RuntimeStep::Assert { actor, .. }
            | RuntimeStep::Retract { actor, .. }
            | RuntimeStep::Clock { actor }
            | RuntimeStep::Random { actor, .. } => vec![actor.as_str()],
        }
    }

    pub fn primary_actor(&self) -> &str {
        match self {
            RuntimeStep::Send { from, .. } => from,
            RuntimeStep::Observe { actor, .. }
            | RuntimeStep::Assert { actor, .. }
            | RuntimeStep::Retract { actor, .. }
            | RuntimeStep::Clock { actor }
            | RuntimeStep::Random { actor, .. } => actor,
        }
    }
}
