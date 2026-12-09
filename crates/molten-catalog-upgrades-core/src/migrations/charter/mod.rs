//! Upgrade plans: inputs, the canonical `<upgrade-plan-v1 ...>` value, its parser, admission, the
//! strict Octet source-gate binding, and name-move planning.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod admission;
mod decode;
mod encode;
mod octet;
mod relocation;

use alloc::collections::*;

pub use decode::*;
pub use encode::*;
use molten_preserves_core::model::*;
pub use octet::*;
pub use relocation::*;

use crate::failure::*;
use crate::migrations::*;

/// A plan as an initiator states it; `G` is the strict Octet source-gate receipt representation
/// the caller's [`SourceGatePort`] validates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradePlanInput<G = PackedValue> {
    pub session_id: String,
    pub reason: String,
    pub summary: String,
    pub initiator_ref: String,
    pub capability_refs: Vec<String>,
    pub affected_refs: Vec<String>,
    pub impact_refs: Vec<String>,
    pub tasks: Vec<UpgradeTaskInput>,
    pub compatibility: UpgradeCompatibilityWindow,
    pub rollback_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub source_gate_receipt_values: Vec<G>,
}

/// A request to move a name from one artifact to another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameMovePlanInput<G = PackedValue> {
    pub session_id: String,
    pub name: String,
    pub from_ref: String,
    pub to_ref: String,
    pub initiator_ref: String,
    pub capability_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub source_gate_receipt_values: Vec<G>,
}

/// A parsed, admitted plan; `value` is the plan as the caller holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradePlan<V = PackedValue> {
    pub plan_ref: String,
    pub session_id: String,
    pub reason: String,
    pub summary: String,
    pub initiator_ref: String,
    pub capability_refs: Vec<String>,
    pub affected_refs: Vec<String>,
    pub impact_refs: Vec<String>,
    pub tasks: Vec<UpgradeTask>,
    pub compatibility: UpgradeCompatibilityWindow,
    pub rollback_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub checks: Vec<String>,
    pub value: V,
}

impl<V> UpgradePlan<V> {
    /// The same plan carrying `value`, its caller-side representation.
    pub fn with_value<W>(self, value: W) -> UpgradePlan<W> {
        UpgradePlan {
            plan_ref: self.plan_ref,
            session_id: self.session_id,
            reason: self.reason,
            summary: self.summary,
            initiator_ref: self.initiator_ref,
            capability_refs: self.capability_refs,
            affected_refs: self.affected_refs,
            impact_refs: self.impact_refs,
            tasks: self.tasks,
            compatibility: self.compatibility,
            rollback_refs: self.rollback_refs,
            policy_refs: self.policy_refs,
            evidence_refs: self.evidence_refs,
            checks: self.checks,
            value,
        }
    }

    /// The task `task_id` of this plan.
    pub fn task(&self, task_id: &str) -> Result<&UpgradeTask> {
        self.tasks
            .iter()
            .find(|task| task.task_id == task_id)
            .ok_or_else(|| KernelError::invalid_harness(format!("upgrade plan missing task {task_id}")))
    }

    /// Every ref the plan binds, sorted and distinct: itself, its initiator, capabilities,
    /// affected, impact, rollback, policy and evidence refs, and every task's refs.
    pub fn bound_refs(&self) -> Vec<String> {
        let mut refs = BTreeSet::new();
        refs.insert(self.plan_ref.clone());
        refs.insert(self.initiator_ref.clone());
        for group in [
            &self.capability_refs,
            &self.affected_refs,
            &self.impact_refs,
            &self.rollback_refs,
            &self.policy_refs,
            &self.evidence_refs,
        ] {
            refs.extend(group.iter().cloned());
        }
        for task in &self.tasks {
            refs.extend(super::chores::task_refs(task));
        }
        refs.into_iter().collect()
    }
}
