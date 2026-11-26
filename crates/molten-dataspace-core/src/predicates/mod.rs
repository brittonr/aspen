//! Bounded runtime predicates over turns, patterns, promises, references and authority.
//!
//! Every evaluator returns a canonical receipt whose identity is BLAKE3 over its canonical packed
//! Preserves value, byte-identical to the receipts the `molten` shell produced before extraction.

pub mod actormap;
pub mod authority;
pub mod cleanup;
pub mod pattern;
pub mod promise;
pub mod promise_eval;
pub mod receipt;
pub mod record_pattern;
pub mod refs;
pub mod services;
mod sets;
pub mod snapshot_authority;
pub mod turn_transition;
pub mod visibility;
pub mod vocabulary;

pub use actormap::ActormapTransactionResult;
pub use actormap::RuntimeActormapTransactionState;
pub use actormap::evaluate_actormap_transaction;
pub use authority::ObjectAuthorityResult;
pub use authority::RightsAmplificationResult;
pub use authority::RuntimeObjectAuthorityState;
pub use authority::RuntimeRightsAmplificationState;
pub use authority::evaluate_object_authority;
pub use authority::evaluate_rights_amplification;
pub use cleanup::RevocationCleanupResult;
pub use cleanup::RuntimeRevocationCleanupState;
pub use cleanup::RuntimeVatRollbackCleanupState;
pub use cleanup::VatRollbackCleanupResult;
pub use cleanup::evaluate_revocation_cleanup;
pub use cleanup::evaluate_vat_rollback_cleanup;
pub use pattern::PatternBindings;
pub use pattern::RuntimePattern;
pub use promise::PromisePipelineResult;
pub use promise::PromiseStateResult;
pub use promise::PromiseUseResult;
pub use promise::RuntimePromisePipelineEntry;
pub use promise::RuntimePromisePipelineState;
pub use promise::RuntimePromiseState;
pub use promise::RuntimePromiseUseState;
pub use promise_eval::evaluate_promise_pipeline;
pub use promise_eval::evaluate_promise_state_transition;
pub use promise_eval::evaluate_promise_use;
pub use receipt::RuntimePredicateReceipt;
pub use record_pattern::RecordPattern;
pub use record_pattern::RecordPatternEntry;
pub use refs::DistributedRefLifetimeResult;
pub use refs::NearFarRefsResult;
pub use refs::RuntimeDistributedRefLifetimeState;
pub use refs::RuntimeNearFarRefState;
pub use refs::evaluate_distributed_ref_lifetime;
pub use refs::evaluate_near_far_refs;
pub use services::RuntimeServiceDependenciesState;
pub use services::ServiceDependenciesResult;
pub use services::evaluate_service_dependencies;
pub use snapshot_authority::RuntimeSnapshotAuthorityState;
pub use snapshot_authority::SnapshotAuthorityCheck;
pub use snapshot_authority::SnapshotAuthorityResult;
pub use snapshot_authority::evaluate_snapshot_authority;
pub use snapshot_authority::parse_snapshot_authority_check;
pub use turn_transition::committed_turn_snapshot;
pub use turn_transition::evaluate_turn_transition;
pub use turn_transition::expected_turn_snapshot;
pub use turn_transition::rolled_back_turn_snapshot;
pub use turn_transition::turn_transition_input_ref;
pub use visibility::AssertionVisibilityResult;
pub use visibility::ObserveDeliveryResult;
pub use visibility::PatternMatchResult;
pub use visibility::evaluate_assertion_visibility;
pub use visibility::evaluate_observe_initial_delivery;
pub use visibility::evaluate_pattern_match;
pub use vocabulary::PredicateDecision;
pub use vocabulary::RuntimeActormapTransactionOutcome;
pub use vocabulary::RuntimeObjectAuthorityKind;
pub use vocabulary::RuntimePromiseStatus;
pub use vocabulary::RuntimePromiseUseKind;
pub use vocabulary::RuntimeReferenceCallMode;
pub use vocabulary::RuntimeReferenceKind;
pub use vocabulary::TurnOutcome;

#[cfg(test)]
mod tests;
