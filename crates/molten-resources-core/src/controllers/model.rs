//! Reconcile input/plan, work queue, and reconcile receipt DTOs.

/// Pure reconcile core input — no I/O, no ambient state.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconcileInput {
    pub resource_ref: String,
    pub resource_type: String,
    pub generation: u64,
    pub desired_state_ref: String,
    pub observed_state_summary_ref: Option<String>,
    pub status_summary_ref: Option<String>,
    pub dependency_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub authority_refs: Vec<String>,
    pub prior_plan_refs: Vec<String>,
    pub prior_effect_refs: Vec<String>,
    pub prior_status_refs: Vec<String>,
    pub retry_attempt: u64,
    pub backoff_profile: Option<String>,
}

/// The pure core produces one of these outcomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReconcilePlan {
    NoOp {
        reason: String,
        condition_candidates: Vec<String>,
    },
    ActionPlan {
        effect_intents: Vec<EffectIntent>,
        required_admission_refs: Vec<String>,
    },
    RetryPlan {
        backoff_profile: String,
        next_eligible_attempt: u64,
        diagnostics: Vec<String>,
    },
    TerminalDenial {
        diagnostics: Vec<String>,
    },
}

/// An effect intent in an action plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectIntent {
    pub kind: String,
    pub target_ref: String,
    pub payload_ref: String,
    pub admission_refs: Vec<String>,
}

/// A coalesced work queue item for reconciliation scheduling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkQueueItem {
    pub resource_ref: String,
    pub generation: u64,
    pub causes: Vec<String>,
    pub coalesced_event_refs: Vec<String>,
    pub retry_attempt: u64,
    pub backoff_profile: Option<String>,
    pub terminal: bool,
    pub terminal_reason: Option<String>,
}

/// Work queue scheduling decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkQueueDecision {
    pub pass: bool,
    pub item: Option<WorkQueueItem>,
    pub diagnostics: Vec<String>,
}

/// A reconciliation receipt binding plan, admission, effects, and status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconcileReceipt {
    pub resource_ref: String,
    pub generation: u64,
    pub plan_ref: String,
    pub admission_refs: Vec<String>,
    pub effect_refs: Vec<String>,
    pub status_update_ref: Option<String>,
    pub canonical_ref: Option<String>,
}

/// Input validation for a reconciliation completion claim.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconcileCompletionInput {
    pub resource_ref: String,
    pub claimed_generation: u64,
    pub current_generation: u64,
    pub has_admitted_plan: bool,
    pub has_effect_receipts: Vec<String>,
    pub required_effect_intents: Vec<String>,
    pub has_status_update: bool,
}

/// Result of reconcile completion validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconcileCompletionDecision {
    pub pass: bool,
    pub diagnostics: Vec<String>,
}
