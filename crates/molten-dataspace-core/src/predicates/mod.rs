//! Bounded runtime predicates over turns, patterns, promises, references and authority.
//!
//! Every evaluator returns a canonical receipt whose identity is BLAKE3 over its canonical packed
//! Preserves value, byte-identical to the receipts the `molten` shell produced before extraction.

#[doc(hidden)]
#[path = "receipt.rs"]
pub mod attestation;
#[doc(hidden)]
#[path = "vat/authority.rs"]
pub mod capability;
#[doc(hidden)]
#[path = "vat/snapshot.rs"]
pub mod custody;
#[doc(hidden)]
#[path = "dataspace/transition.rs"]
pub mod delta;
#[doc(hidden)]
#[path = "vat/refs.rs"]
pub mod distance;
#[doc(hidden)]
#[path = "vat/promise.rs"]
pub mod eventual;
#[doc(hidden)]
#[path = "vat/actormap.rs"]
pub mod ledger;
#[doc(hidden)]
#[path = "dataspace/pattern.rs"]
pub mod matcher;
#[doc(hidden)]
#[path = "dataspace/visibility.rs"]
pub mod observation;
pub mod services;
mod sets;
#[doc(hidden)]
#[path = "vat/settle.rs"]
pub mod settlement;
#[doc(hidden)]
#[path = "dataspace/record.rs"]
pub mod shapes;
#[doc(hidden)]
#[path = "vat/cleanup.rs"]
pub mod teardown;
pub mod vocabulary;

compat_module!(actormap, ledger);
compat_module!(authority, capability);
compat_module!(cleanup, teardown);
compat_module!(pattern, matcher);
compat_module!(promise, eventual);
compat_module!(promise_eval, settlement);
compat_module!(receipt, attestation);
compat_module!(record_pattern, shapes);
compat_module!(refs, distance);
compat_module!(snapshot_authority, custody);
compat_module!(turn_transition, delta);
compat_module!(visibility, observation);

pub use attestation::RuntimePredicateReceipt;
pub use capability::ObjectAuthorityResult;
pub use capability::RightsAmplificationResult;
pub use capability::RuntimeObjectAuthorityState;
pub use capability::RuntimeRightsAmplificationState;
pub use capability::evaluate_object_authority;
pub use capability::evaluate_rights_amplification;
pub use custody::RuntimeSnapshotAuthorityState;
pub use custody::SnapshotAuthorityCheck;
pub use custody::SnapshotAuthorityResult;
pub use custody::evaluate_snapshot_authority;
pub use custody::parse_snapshot_authority_check;
pub use delta::committed_turn_snapshot;
pub use delta::evaluate_turn_transition;
pub use delta::expected_turn_snapshot;
pub use delta::rolled_back_turn_snapshot;
pub use delta::turn_transition_input_ref;
pub use distance::DistributedRefLifetimeResult;
pub use distance::NearFarRefsResult;
pub use distance::RuntimeDistributedRefLifetimeState;
pub use distance::RuntimeNearFarRefState;
pub use distance::evaluate_distributed_ref_lifetime;
pub use distance::evaluate_near_far_refs;
pub use eventual::PromisePipelineResult;
pub use eventual::PromiseStateResult;
pub use eventual::PromiseUseResult;
pub use eventual::RuntimePromisePipelineEntry;
pub use eventual::RuntimePromisePipelineState;
pub use eventual::RuntimePromiseState;
pub use eventual::RuntimePromiseUseState;
pub use ledger::ActormapTransactionResult;
pub use ledger::RuntimeActormapTransactionState;
pub use ledger::evaluate_actormap_transaction;
pub use matcher::PatternBindings;
pub use matcher::RuntimePattern;
pub use observation::AssertionVisibilityResult;
pub use observation::ObserveDeliveryResult;
pub use observation::PatternMatchResult;
pub use observation::evaluate_assertion_visibility;
pub use observation::evaluate_observe_initial_delivery;
pub use observation::evaluate_pattern_match;
pub use services::RuntimeServiceDependenciesState;
pub use services::ServiceDependenciesResult;
pub use services::evaluate_service_dependencies;
pub use settlement::evaluate_promise_pipeline;
pub use settlement::evaluate_promise_state_transition;
pub use settlement::evaluate_promise_use;
pub use shapes::RecordPattern;
pub use shapes::RecordPatternEntry;
pub use teardown::RevocationCleanupResult;
pub use teardown::RuntimeRevocationCleanupState;
pub use teardown::RuntimeVatRollbackCleanupState;
pub use teardown::VatRollbackCleanupResult;
pub use teardown::evaluate_revocation_cleanup;
pub use teardown::evaluate_vat_rollback_cleanup;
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
