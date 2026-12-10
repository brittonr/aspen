//! The bounded record collections one run accumulates.

use molten_preserves_core::model::*;

use super::super::codec::read::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The records one demand produced: always a lifecycle receipt, and for a started service its
/// status, readiness assertion, replay identity and turn context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DemandOutcome {
    pub(crate) lifecycle_receipt: PackedValue,
    pub(crate) status: Option<PackedValue>,
    pub(crate) readiness: Option<PackedValue>,
    pub(crate) replay_identity: Option<PackedValue>,
    pub(crate) turn_context: Option<PackedValue>,
}

impl DemandOutcome {
    /// An outcome that produced only its lifecycle receipt.
    pub(crate) fn receipt_only(lifecycle_receipt: PackedValue) -> Self {
        Self {
            lifecycle_receipt,
            status: None,
            readiness: None,
            replay_identity: None,
            turn_context: None,
        }
    }
}

/// A labelled collection that denies growing past [`MAX_RUNTIME_ITEMS`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BoundedValues {
    label: &'static str,
    values: Vec<PackedValue>,
}

impl BoundedValues {
    fn empty(label: &'static str) -> Self {
        Self {
            label,
            values: Vec::new(),
        }
    }

    fn from_values(label: &'static str, values: Vec<PackedValue>) -> Self {
        Self { label, values }
    }

    fn push(&mut self, value: PackedValue) -> Result<()> {
        let total = self.values.len().checked_add(1).ok_or_else(|| denial(format!("{} count overflow", self.label)))?;
        ensure_count_at_most(total, self.label)?;
        self.values.push(value);
        Ok(())
    }

    pub(crate) fn as_slice(&self) -> &[PackedValue] {
        &self.values
    }

    pub(crate) fn into_values(self) -> Vec<PackedValue> {
        self.values
    }
}

/// Every record a run emitted, in emission order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Artifacts {
    pub(crate) lifecycle_receipts: BoundedValues,
    pub(crate) statuses: BoundedValues,
    pub(crate) readiness_assertions: BoundedValues,
    pub(crate) replay_identities: BoundedValues,
    pub(crate) turn_contexts: BoundedValues,
}

impl Artifacts {
    /// The artifacts of a run whose suite carried `statuses`.
    pub(crate) fn new(statuses: Vec<PackedValue>) -> Self {
        Self {
            lifecycle_receipts: BoundedValues::empty("service lifecycle receipts"),
            statuses: BoundedValues::from_values("service statuses", statuses),
            readiness_assertions: BoundedValues::empty("service readiness assertions"),
            replay_identities: BoundedValues::empty("service replay identities"),
            turn_contexts: BoundedValues::empty("service turn contexts"),
        }
    }

    pub(crate) fn push_outcome(&mut self, outcome: DemandOutcome) -> Result<()> {
        self.lifecycle_receipts.push(outcome.lifecycle_receipt)?;
        push_some(&mut self.statuses, outcome.status)?;
        push_some(&mut self.readiness_assertions, outcome.readiness)?;
        push_some(&mut self.replay_identities, outcome.replay_identity)?;
        push_some(&mut self.turn_contexts, outcome.turn_context)
    }
}

fn push_some(values: &mut BoundedValues, value: Option<PackedValue>) -> Result<()> {
    match value {
        Some(value) => values.push(value),
        None => Ok(()),
    }
}
