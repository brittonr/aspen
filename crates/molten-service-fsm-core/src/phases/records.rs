//! Lifecycle inputs and the canonical records and receipts built from them.

use molten_dataspace_core::dataspace::*;
use molten_dataspace_core::journal::*;
use molten_preserves_core::model::*;

use super::vocabulary::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitionInput {
    pub entity_kind: EntityKind,
    pub entity_id: String,
    pub from_state: State,
    pub to_state: State,
    pub action: Action,
    pub cause: String,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub supervisor_ref: Option<String>,
    pub logical_step: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitionRecord {
    pub transition_ref: String,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitionReceipt {
    pub receipt_ref: String,
    pub transition_ref: String,
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitionReceiptValidation {
    pub receipt_ref: String,
    pub transition_ref: String,
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceEvent {
    pub event_ref: String,
    pub transition_ref: String,
    pub entity_kind: EntityKind,
    pub entity_id: String,
    pub action: Action,
    pub cause: String,
    pub policy_refs: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnFailureInput<'a> {
    pub entity_kind: EntityKind,
    pub entity_id: &'a str,
    pub failure_kind: TurnFailureKind,
    pub cause: &'a str,
    pub before: &'a RuntimeSnapshot,
    pub after_rollback: &'a RuntimeSnapshot,
    pub pending_turn: &'a PendingTurn,
    pub vat_delta_refs: &'a [String],
    pub one_shot_effect_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
    pub logical_step: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnFailureReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeCleanupInput<'a> {
    pub entity_kind: EntityKind,
    pub entity_id: &'a str,
    pub cause: &'a str,
    pub before: &'a RuntimeSnapshot,
    pub after_cleanup: &'a RuntimeSnapshot,
    pub cleanup: &'a RuntimeScopeCleanup,
    pub live_ref_refs: &'a [String],
    pub resource_refs: &'a [String],
    pub evidence_refs: &'a [String],
    pub logical_step: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeCleanupReceipt {
    pub receipt_ref: String,
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub value: PackedValue,
}

pub use self::oversight::*;

mod oversight {
    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct MonitorInput<'a> {
        pub observer_id: &'a str,
        pub child_id: &'a str,
        pub child_failure_ref: &'a str,
        pub policy_refs: &'a [String],
        pub evidence_refs: &'a [String],
        pub logical_step: u64,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct MonitorReceipt {
        pub receipt_ref: String,
        pub decision: String,
        pub diagnostics: Vec<String>,
        pub value: PackedValue,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct RestartWindow {
        pub start_step: u64,
        pub end_step: u64,
        pub max_restarts: u64,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SupervisorPolicy {
        pub supervisor_id: String,
        pub strategy: RestartStrategy,
        pub restart_window: Option<RestartWindow>,
        pub policy_refs: Vec<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SupervisorDecisionInput<'a> {
        pub policy: &'a SupervisorPolicy,
        pub child_id: &'a str,
        pub child_failure_ref: &'a str,
        pub restart_count_in_window: u64,
        pub logical_step: u64,
        pub evidence_refs: &'a [String],
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct SupervisorDecisionReceipt {
        pub receipt_ref: String,
        pub decision: String,
        pub diagnostics: Vec<String>,
        pub value: PackedValue,
    }
}
