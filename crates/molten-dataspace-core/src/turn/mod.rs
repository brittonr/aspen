//! Turn vocabulary: steps, staged actions, committed records, events and causes.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod causality;
pub(crate) mod command;
pub(crate) mod events;
pub(crate) mod provenance;
pub(crate) mod records;

pub use causality::*;
pub use command::*;
pub use events::*;
pub use provenance::*;
pub use records::*;

struct ActorValueRecord<'a> {
    label: &'a str,
    actor: &'a str,
    value: &'a crate::datum::RuntimeValue,
    ref_label: &'a str,
}

/// `<{label} actor value <{ref_label} "blake3:...">>`.
fn actor_value(input: ActorValueRecord<'_>) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record(input.label, vec![
        molten_preserves_core::build::string(input.actor),
        input.value.as_packed().clone(),
        value_ref_record(input.ref_label, input.value),
    ])
}

/// Sampling flag for W3C `traceparent` header rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TraceSampling {
    Sampled,
    Unsampled,
}

impl TraceSampling {
    pub const fn flags_str(self) -> &'static str {
        match self {
            Self::Sampled => "01",
            Self::Unsampled => "00",
        }
    }
}

/// The lifecycle state of a facet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum RuntimeFacetState {
    Running,
    Stopped,
}

impl RuntimeFacetState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Stopped => "stopped",
        }
    }
}

/// A recorded nondeterministic effect.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RuntimeEffect {
    Clock,
    Random,
}

impl RuntimeEffect {
    pub fn as_str(&self) -> &'static str {
        match self {
            RuntimeEffect::Clock => "clock",
            RuntimeEffect::Random => "random",
        }
    }
}

/// A staged turn: the actions it would commit and the events it emitted while staging.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingTurn {
    pub(crate) actions: Vec<TurnAction>,
    pub(crate) events: Vec<RuntimeEvent>,
    pub(crate) actor: String,
    pub(crate) cause: RuntimeTurnCause,
}

impl PendingTurn {
    pub(crate) fn new() -> Self {
        Self::with_cause(String::new(), RuntimeTurnCause::external("runtime-turn"))
    }

    /// A pending turn with the cause that produced it.
    pub(crate) fn with_cause(actor: String, cause: RuntimeTurnCause) -> Self {
        Self {
            actions: Vec::new(),
            events: Vec::new(),
            actor,
            cause,
        }
    }

    /// The staged actions, in staging order.
    pub fn actions(&self) -> &[TurnAction] {
        &self.actions
    }

    /// The events staging emitted, in order.
    pub fn events(&self) -> &[RuntimeEvent] {
        &self.events
    }

    /// The actor the turn is attributed to.
    pub fn actor(&self) -> &str {
        &self.actor
    }

    /// The cause the turn records when it commits.
    pub fn cause(&self) -> &RuntimeTurnCause {
        &self.cause
    }
}

/// One staged change to the dataspace.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum TurnAction {
    Send(RuntimeMessage),
    Observe(RuntimeObserver),
    Assert(RuntimeAssertion),
    Retract(RuntimeAssertion),
    RemoveObserver(RuntimeObserver),
    FacetCreate(RuntimeFacet),
    FacetStop(String),
}

#[cfg(test)]
mod tests;
