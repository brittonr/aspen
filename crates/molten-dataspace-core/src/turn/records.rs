//! Committed dataspace records: messages, assertions, observers and facets.

use molten_preserves_core::build::canonical_hash;
use molten_preserves_core::build::record;
use molten_preserves_core::build::string;
use molten_preserves_core::model::PackedValue;

use crate::value::RuntimeValue;

/// `<{ref_label} "blake3:...">` naming a value by its canonical ref.
pub(crate) fn value_ref_record(ref_label: &str, value: &RuntimeValue) -> PackedValue {
    record(ref_label, vec![string(value.value_ref())])
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RuntimeMessage {
    pub from: String,
    pub to: String,
    pub body: RuntimeValue,
}

impl RuntimeMessage {
    pub fn to_value(&self) -> PackedValue {
        record("runtime-message-v1", vec![
            string(&self.from),
            string(&self.to),
            self.body.as_packed().clone(),
            value_ref_record("body-ref", &self.body),
        ])
    }

    pub fn message_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RuntimeAssertion {
    pub actor: String,
    pub value: RuntimeValue,
    pub facet: Option<String>,
}

impl RuntimeAssertion {
    pub fn to_value(&self) -> PackedValue {
        record("runtime-assertion-v1", vec![
            string(&self.actor),
            self.value.as_packed().clone(),
            value_ref_record("value-ref", &self.value),
            string(self.facet.as_deref().unwrap_or("")),
        ])
    }

    pub fn assertion_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RuntimeObserver {
    pub actor: String,
    pub pattern: RuntimeValue,
    pub facet: Option<String>,
}

impl RuntimeObserver {
    pub fn to_value(&self) -> PackedValue {
        record("runtime-observer-v1", vec![
            string(&self.actor),
            self.pattern.as_packed().clone(),
            value_ref_record("pattern-ref", &self.pattern),
            string(self.facet.as_deref().unwrap_or("")),
        ])
    }

    pub fn observer_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RuntimeFacet {
    pub facet_id: String,
    pub actor: String,
    pub parent: Option<String>,
    pub state: super::RuntimeFacetState,
    pub stop_handler_ref: Option<String>,
}

impl RuntimeFacet {
    pub fn to_value(&self) -> PackedValue {
        record("runtime-facet-v1", vec![
            string(&self.facet_id),
            string(&self.actor),
            string(self.parent.as_deref().unwrap_or("")),
            string(self.state.as_str()),
            string(self.stop_handler_ref.as_deref().unwrap_or("")),
        ])
    }

    pub fn facet_ref(&self) -> String {
        canonical_hash(&self.to_value())
    }
}
