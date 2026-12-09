//! Upgrade tasks: their values, shape admission, per-kind outcomes, and rollback decisions.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod admission;
mod relabel;
mod rewind;
mod verdicts;
mod wire;

pub use admission::*;
pub use relabel::*;
pub use rewind::*;
pub use verdicts::*;
pub use wire::*;

/// A task as a plan author states it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeTaskInput {
    pub task_id: String,
    pub kind: String,
    pub subject: String,
    pub from_ref: Option<String>,
    pub to_ref: Option<String>,
    pub precondition_refs: Vec<String>,
    pub postcondition_refs: Vec<String>,
    pub reversible: bool,
}

/// A task read back from a canonical plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeTask {
    pub task_id: String,
    pub kind: String,
    pub subject: String,
    pub from_ref: Option<String>,
    pub to_ref: Option<String>,
    pub precondition_refs: Vec<String>,
    pub postcondition_refs: Vec<String>,
    pub reversible: bool,
}
