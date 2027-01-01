//! The dataspace state machine: committed snapshots, staged turns, facets and recorded effects.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[path = "ops/effects.rs"]
pub mod effects;
#[path = "ops/facets.rs"]
pub mod facets;
#[doc(hidden)]
pub mod liveness;
#[doc(hidden)]
#[path = "ops/loopback.rs"]
pub mod loopback;
#[doc(hidden)]
pub mod parsing;
pub mod restore;
pub mod staging;
pub mod turns;

use alloc::collections::*;

pub use effects::RuntimeRecordedEffectTransition;
pub use effects::recorded_effect_response_transition;
pub use liveness::SERVICE_DEMAND_SCHEMA;
pub use liveness::ServiceDemandAssertion;
pub use liveness::ServiceDemandKind;
pub use liveness::ServiceDemandSet;
pub use loopback::LocalAdapter;
pub use loopback::LocalDelivery;
pub use loopback::LocalRoute;
pub use loopback::LocalRouteMatch;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::journal::*;

/// The rollback reason of a retraction the actor does not hold.
pub const RETRACTION_WITHOUT_ASSERTION: &str = "runtime retraction requires a committed assertion";
pub(crate) const MAX_FACET_ID_BYTES: usize = 128;
pub(crate) const MAX_FACET_DEPTH: usize = 32;
pub(crate) const MAX_FACETS: usize = 1024;
/// The largest message, assertion or observer set a restorable snapshot holds.
pub(crate) const MAX_SNAPSHOT_ENTRIES: usize = 4096;

// r[impl molten.runtime_spine.canonical_content_refs.runtime_values]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeSnapshot {
    pub logical_time: u64,
    pub rng_state: u64,
    pub effect_sequence: u64,
    pub messages: BTreeSet<RuntimeMessage>,
    pub assertions: BTreeSet<RuntimeAssertion>,
    pub observers: BTreeSet<RuntimeObserver>,
    pub facets: BTreeMap<String, RuntimeFacet>,
}

impl RuntimeSnapshot {
    pub fn to_value(&self) -> PackedValue {
        record("runtime-snapshot-v1", vec![
            u64_value(self.logical_time),
            u64_value(self.rng_state),
            u64_value(self.effect_sequence),
            sequence(self.messages.iter().map(RuntimeMessage::to_value).collect()),
            sequence(self.assertions.iter().map(RuntimeAssertion::to_value).collect()),
            sequence(self.observers.iter().map(RuntimeObserver::to_value).collect()),
            sequence(self.facets.values().map(RuntimeFacet::to_value).collect()),
        ])
    }

    pub fn snapshot_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }

    pub fn canonical_bytes(&self) -> Vec<u8> {
        molten_preserves_core::writer::encode_canonical(&self.to_value())
    }
}

/// The live dataspace: committed state plus the deterministic clock, RNG and effect counters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeState {
    logical_time: u64,
    rng_state: u64,
    effect_sequence: u64,
    messages: BTreeSet<RuntimeMessage>,
    assertions: BTreeSet<RuntimeAssertion>,
    observers: BTreeSet<RuntimeObserver>,
    facets: BTreeMap<String, RuntimeFacet>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeScopeCleanup {
    pub actor: String,
    pub assertion_refs: Vec<String>,
    pub observer_refs: Vec<String>,
    pub message_refs: Vec<String>,
    /// The cause of the cleanup. A scope cleanup is caused by cleanup.
    pub cause: RuntimeTurnCause,
}

impl RuntimeState {
    pub fn new(seed: u64) -> Self {
        Self {
            logical_time: 0,
            rng_state: seed.max(1),
            effect_sequence: 0,
            messages: BTreeSet::new(),
            assertions: BTreeSet::new(),
            observers: BTreeSet::new(),
            facets: BTreeMap::new(),
        }
    }

    /// Reconstruct committed state only. This does not restore authority, activate handlers, run
    /// facet cleanup, or replay outstanding effects.
    pub fn from_snapshot(snapshot: RuntimeSnapshot) -> crate::denial::Result<Self> {
        snapshot.validate_for_restore()?;
        let mut state = Self::new(snapshot.rng_state);
        state.overwrite_from_snapshot(snapshot);
        Ok(state)
    }

    pub fn snapshot(&self) -> RuntimeSnapshot {
        RuntimeSnapshot {
            logical_time: self.logical_time,
            rng_state: self.rng_state,
            effect_sequence: self.effect_sequence,
            messages: self.messages.clone(),
            assertions: self.assertions.clone(),
            observers: self.observers.clone(),
            facets: self.facets.clone(),
        }
    }

    /// Inspect committed live assertions without cloning unrelated runtime state.
    pub fn live_assertions(&self) -> &BTreeSet<RuntimeAssertion> {
        &self.assertions
    }

    fn overwrite_from_snapshot(&mut self, snapshot: RuntimeSnapshot) {
        self.logical_time = snapshot.logical_time;
        self.rng_state = snapshot.rng_state;
        self.effect_sequence = snapshot.effect_sequence;
        self.messages = snapshot.messages;
        self.assertions = snapshot.assertions;
        self.observers = snapshot.observers;
        self.facets = snapshot.facets;
    }
}

#[cfg(test)]
mod tests;
