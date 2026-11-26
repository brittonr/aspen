type ActorId = super::ActorId;
type Envelope = super::Envelope;
type EnvelopeBoundary = super::EnvelopeBoundary;
type IoValue = preserves::IOValue;
type MoltenError = crate::error::Failure;
type OrderedMap<Key, Value> = std::collections::BTreeMap<Key, Value>;
type OrderedSet<Value> = std::collections::BTreeSet<Value>;
type PendingTurn = super::PendingTurn;
type AdmissionRequest = super::AdmissionRequest;
type CapabilityContext = super::CapabilityContext;
type PredicateDecision = super::PredicateDecision;
type Result<T> = crate::error::Result<T>;
type RuntimePattern = super::RuntimePattern;
type Assertion = super::RuntimeAssertion;
type Effect = super::RuntimeEffect;
type Event = super::RuntimeEvent;
type Facet = super::RuntimeFacet;
type FacetState = super::RuntimeFacetState;
type Message = super::RuntimeMessage;
type Observer = super::RuntimeObserver;
type PredicateReceipt = super::RuntimePredicateReceipt;
type Step = super::RuntimeStep;
type Value = super::RuntimeValue;
type TurnAction = super::TurnAction;
type TurnOutcome = super::TurnOutcome;

const RETRACTION_WITHOUT_ASSERTION: &str = "runtime retraction requires a committed assertion";

fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::preserves_rail::canonical_hash(value)
}

fn committed_turn_snapshot(before: &RuntimeSnapshot, turn: &PendingTurn) -> RuntimeSnapshot {
    super::committed_turn_snapshot(before, turn)
}

fn evaluate_turn_transition(
    before: &RuntimeSnapshot,
    turn: &PendingTurn,
    after: &RuntimeSnapshot,
    outcome: TurnOutcome,
) -> Result<PredicateReceipt> {
    super::evaluate_turn_transition(before, turn, after, outcome)
}

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::record(label, fields)
}

fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::sequence(values)
}

fn u64_value(value: u64) -> IoValue {
    crate::preserves_rail::u64_value(value)
}

// r[impl molten.runtime_spine.canonical_content_refs.runtime_values]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeSnapshot {
    pub logical_time: u64,
    pub rng_state: u64,
    pub effect_sequence: u64,
    pub messages: OrderedSet<Message>,
    pub assertions: OrderedSet<Assertion>,
    pub observers: OrderedSet<Observer>,
    pub facets: OrderedMap<String, super::RuntimeFacet>,
}

impl RuntimeSnapshot {
    pub fn to_value(&self) -> IoValue {
        record("runtime-snapshot-v1", vec![
            u64_value(self.logical_time),
            u64_value(self.rng_state),
            u64_value(self.effect_sequence),
            sequence(self.messages.iter().map(Message::to_value).collect()),
            sequence(self.assertions.iter().map(Assertion::to_value).collect()),
            sequence(self.observers.iter().map(Observer::to_value).collect()),
            sequence(self.facets.values().map(super::RuntimeFacet::to_value).collect()),
        ])
    }

    pub fn snapshot_ref(&self) -> Result<String> {
        canonical_hash(&self.to_value())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeState {
    logical_time: u64,
    rng_state: u64,
    effect_sequence: u64,
    messages: OrderedSet<Message>,
    assertions: OrderedSet<Assertion>,
    observers: OrderedSet<Observer>,
    facets: OrderedMap<String, super::RuntimeFacet>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeScopeCleanup {
    pub actor: String,
    pub assertion_refs: Vec<String>,
    pub observer_refs: Vec<String>,
    pub message_refs: Vec<String>,
    /// The cause of the cleanup. A scope cleanup is caused by cleanup.
    pub cause: super::RuntimeTurnCause,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalDelivery {
    pub actor: ActorId,
    pub boundary: EnvelopeBoundary,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct LocalSubscription {
    pattern_ref: String,
    pattern: RuntimePattern,
}

impl LocalSubscription {
    fn new(pattern: RuntimePattern) -> Result<Self> {
        pattern.validate()?;
        Ok(Self {
            pattern_ref: pattern.pattern_ref()?,
            pattern,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalAdapter {
    subscriptions: OrderedMap<String, OrderedSet<LocalSubscription>>,
}

impl LocalAdapter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_actor(&mut self, actor: ActorId) {
        self.subscriptions.entry(actor.into_string()).or_default();
    }

    pub fn observe_subject(&mut self, actor: ActorId, subject: &Value) {
        if let Ok(subscription) = LocalSubscription::new(RuntimePattern::exact(subject.clone())) {
            self.subscriptions.entry(actor.into_string()).or_default().insert(subscription);
        }
    }

    pub fn observe_pattern(&mut self, actor: ActorId, pattern: RuntimePattern) -> Result<()> {
        let subscription = LocalSubscription::new(pattern)?;
        self.subscriptions.entry(actor.into_string()).or_default().insert(subscription);
        Ok(())
    }

    pub fn observe_pattern_value(&mut self, actor: ActorId, pattern: &Value) -> Result<()> {
        self.observe_pattern(actor, RuntimePattern::from_observe_value(pattern)?)
    }

    /// Route an envelope to every registered actor with a matching subscription. Each actor
    /// receives at most one delivery, recorded with the first subscription that matched.
    pub fn route(&self, envelope: &Envelope) -> Result<LocalRoute> {
        let boundary = envelope.boundary()?;
        let mut matches = Vec::with_capacity(self.subscriptions.len());
        for (actor, subscriptions) in &self.subscriptions {
            for subscription in subscriptions {
                // r[impl molten.preserves_boundary_codegen.pattern_routing]
                if subscription.pattern.matches_value(&envelope.subject)?.0 {
                    matches.push(LocalRouteMatch {
                        delivery: LocalDelivery {
                            actor: ActorId::parse(actor.clone())?,
                            boundary: boundary.clone(),
                        },
                        pattern_ref: subscription.pattern_ref.clone(),
                    });
                    break;
                }
            }
        }
        Ok(LocalRoute {
            subject_ref: envelope.subject.value_ref().to_string(),
            matches,
        })
    }
}

/// One delivery chosen by `LocalAdapter::route`, with the subscription pattern that matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalRouteMatch {
    pub delivery: LocalDelivery,
    pub pattern_ref: String,
}

/// The deliveries of one routed envelope, in actor order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalRoute {
    pub subject_ref: String,
    pub matches: Vec<LocalRouteMatch>,
}

impl LocalRoute {
    pub fn into_deliveries(self) -> Vec<LocalDelivery> {
        self.matches.into_iter().map(|route_match| route_match.delivery).collect()
    }
}

mod routing;
pub use routing::LocalAdapterRouting;

pub mod cache;

mod state;
mod syndicate;
pub use state::RuntimeRecordedEffectTransition;
pub use state::SERVICE_DEMAND_SCHEMA;
pub use state::ServiceDemandAssertion;
pub use state::ServiceDemandKind;
pub use state::ServiceDemandSet;
pub use state::recorded_effect_response_transition;
pub use syndicate::FlowControlReceipt;
pub use syndicate::ParityReceipt;
pub use syndicate::ReferenceHarness;
pub use syndicate::ReferenceRun;
pub use syndicate::ResourceBudget;
pub use syndicate::TraceEvidence;
pub use syndicate::run_reference_harness;

#[cfg(test)]
mod tests;
