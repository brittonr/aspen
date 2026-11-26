//! The local dataspace adapter: per-actor subscriptions and pure envelope routing.
//!
//! Tracing of routing decisions stays in the `molten` shell, which logs the route this module
//! returns.

use alloc::collections::BTreeMap;
use alloc::collections::BTreeSet;

use crate::envelope::ActorId;
use crate::envelope::Envelope;
use crate::envelope::EnvelopeBoundary;
use crate::error::Result;
use crate::predicates::RuntimePattern;
use crate::value::RuntimeValue;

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
            pattern_ref: pattern.pattern_ref(),
            pattern,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LocalAdapter {
    subscriptions: BTreeMap<String, BTreeSet<LocalSubscription>>,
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

impl LocalAdapter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_actor(&mut self, actor: ActorId) {
        self.subscriptions.entry(actor.into_string()).or_default();
    }

    pub fn observe_subject(&mut self, actor: ActorId, subject: &RuntimeValue) {
        if let Ok(subscription) = LocalSubscription::new(RuntimePattern::exact(subject.clone())) {
            self.subscriptions.entry(actor.into_string()).or_default().insert(subscription);
        }
    }

    pub fn observe_pattern(&mut self, actor: ActorId, pattern: RuntimePattern) -> Result<()> {
        let subscription = LocalSubscription::new(pattern)?;
        self.subscriptions.entry(actor.into_string()).or_default().insert(subscription);
        Ok(())
    }

    pub fn observe_pattern_value(&mut self, actor: ActorId, pattern: &RuntimeValue) -> Result<()> {
        self.observe_pattern(actor, RuntimePattern::from_observe_value(pattern)?)
    }

    /// Route an envelope to every registered actor with a matching subscription. Each actor
    /// receives at most one delivery, recorded with the first subscription that matched.
    pub fn route(&self, envelope: &Envelope) -> Result<LocalRoute> {
        let boundary = envelope.boundary();
        let mut matches = Vec::with_capacity(self.subscriptions.len());
        for (actor, subscriptions) in &self.subscriptions {
            if let Some(pattern_ref) = first_match(subscriptions, &envelope.subject)? {
                matches.push(LocalRouteMatch {
                    delivery: LocalDelivery {
                        actor: ActorId::parse(actor.clone())?,
                        boundary: boundary.clone(),
                    },
                    pattern_ref,
                });
            }
        }
        Ok(LocalRoute {
            subject_ref: envelope.subject.value_ref().to_string(),
            matches,
        })
    }
}

/// The pattern ref of the first subscription that matches `subject`.
fn first_match(subscriptions: &BTreeSet<LocalSubscription>, subject: &RuntimeValue) -> Result<Option<String>> {
    for subscription in subscriptions {
        // r[impl molten.preserves_boundary_codegen.pattern_routing]
        if subscription.pattern.matches_value(subject)?.0 {
            return Ok(Some(subscription.pattern_ref.clone()));
        }
    }
    Ok(None)
}
