//! A session's receipt-backed task status.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeTaskStatus {
    pub task_id: String,
    pub kind: String,
    pub done: bool,
    pub receipt_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeStatus {
    pub plan_ref: String,
    pub session_id: String,
    pub tasks: Vec<UpgradeTaskStatus>,
    pub remaining_task_ids: Vec<String>,
}
