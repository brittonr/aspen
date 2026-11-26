//! Resource reconciliation controllers — pure deterministic planning core, work queue, and
//! effect commit receipts.
//!
//! Adapts the Kubernetes controller/operator reconcile loop but preserves Aspen's functional-core /
//! imperative-shell boundary. The core produces a no-op, action plan, retry plan, or denial from
//! explicit input summaries.

mod model;
mod plan;
mod queue;

pub use model::EffectIntent;
pub use model::ReconcileCompletionDecision;
pub use model::ReconcileCompletionInput;
pub use model::ReconcileInput;
pub use model::ReconcilePlan;
pub use model::ReconcileReceipt;
pub use model::WorkQueueDecision;
pub use model::WorkQueueItem;
pub use plan::evaluate_reconcile;
pub use plan::validate_reconcile_completion;
pub use queue::coalesce_work_queue_item;
pub use queue::schedule_retry;

pub const MAX_DEPENDENCIES: usize = 256;
pub const MAX_EFFECT_INTENTS: usize = 128;
pub const MAX_BACKOFF_ATTEMPTS: u64 = 10_000;
pub const MAX_COALESCE_EVENTS: usize = 64;
const _: () = assert!(MAX_DEPENDENCIES > 0);
const _: () = assert!(MAX_EFFECT_INTENTS > 0);
const _: () = assert!(MAX_BACKOFF_ATTEMPTS > 0);
