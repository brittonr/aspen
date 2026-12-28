use super::super::*;
use super::cases::expected_failure_cases;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

struct ContractSpec {
    mutation: WorldMutationKind,
    owner: WorldMutationOwner,
    operation_domain: OperationIdentityDomain,
    expected_pre_state: &'static str,
    effect: WorldMutationEffect,
    linearization_point: LinearizationPoint,
    durable_record: DurableRecordKind,
    uncertain_window: UncertainWindow,
    reconciliation_entry: ReconciliationEntry,
    support: MutationSupport,
}

const CAPTURE_SPEC: ContractSpec = ContractSpec {
    mutation: WorldMutationKind::Capture,
    owner: WorldMutationOwner::WorldCommit,
    operation_domain: OperationIdentityDomain::Capture,
    expected_pre_state: "complete-capture-inputs-and-absent-or-identical-commit",
    effect: WorldMutationEffect::PublishImmutableCommit,
    linearization_point: LinearizationPoint::ImmutableObjectPublication,
    durable_record: DurableRecordKind::CaptureReceipt,
    uncertain_window: UncertainWindow::PublicationBeforeReceipt,
    reconciliation_entry: ReconciliationEntry::CaptureReadBack,
    support: MutationSupport::Supported,
};

const HEAD_SPEC: ContractSpec = ContractSpec {
    mutation: WorldMutationKind::Head,
    owner: WorldMutationOwner::WorldHead,
    operation_domain: OperationIdentityDomain::HeadTransition,
    expected_pre_state: "exact-head-and-generation-with-current-authority",
    effect: WorldMutationEffect::CompareAndSwapHead,
    linearization_point: LinearizationPoint::HeadTransactionCommit,
    durable_record: DurableRecordKind::HeadTransitionReceipt,
    uncertain_window: UncertainWindow::CommitBeforeResponse,
    reconciliation_entry: ReconciliationEntry::HeadReadBack,
    support: MutationSupport::Supported,
};

const PROMOTION_SPEC: ContractSpec = ContractSpec {
    mutation: WorldMutationKind::Promotion,
    owner: WorldMutationOwner::WorldPromotion,
    operation_domain: OperationIdentityDomain::PromotionTransaction,
    expected_pre_state: "exact-head-generation-authority-and-complete-reservation-set",
    effect: WorldMutationEffect::CommitHeadAndReservations,
    linearization_point: LinearizationPoint::PromotionTransactionCommit,
    durable_record: DurableRecordKind::PromotionAndReservationSet,
    uncertain_window: UncertainWindow::CommitBeforeResponse,
    reconciliation_entry: ReconciliationEntry::PromotionReadBack,
    support: MutationSupport::Supported,
};

const WITNESS_SPEC: ContractSpec = ContractSpec {
    mutation: WorldMutationKind::Witness,
    owner: WorldMutationOwner::WorldHeadWitness,
    operation_domain: OperationIdentityDomain::WitnessFinalization,
    expected_pre_state: "independent-current-witness-observation",
    effect: WorldMutationEffect::FinalizeIndependentWitness,
    linearization_point: LinearizationPoint::WitnessRecordCommit,
    durable_record: DurableRecordKind::IndependentWitnessRecord,
    uncertain_window: UncertainWindow::CommitBeforeResponse,
    reconciliation_entry: ReconciliationEntry::WitnessReadBack,
    support: MutationSupport::UnsupportedIndependentWitness,
};

const OUTBOX_SPEC: ContractSpec = ContractSpec {
    mutation: WorldMutationKind::Outbox,
    owner: WorldMutationOwner::WorldPromotionOutbox,
    operation_domain: OperationIdentityDomain::EffectAttempt,
    expected_pre_state: "committed-reservation-and-durable-attempt-identity",
    effect: WorldMutationEffect::RecordAndDispatchEffectAttempt,
    linearization_point: LinearizationPoint::AttemptRecordCommit,
    durable_record: DurableRecordKind::EffectAttemptRecord,
    uncertain_window: UncertainWindow::ExternalSubmitBeforeObservation,
    reconciliation_entry: ReconciliationEntry::AttemptRecovery,
    support: MutationSupport::Supported,
};

const REPLICATION_SPEC: ContractSpec = ContractSpec {
    mutation: WorldMutationKind::Replication,
    owner: WorldMutationOwner::WorldDistribution,
    operation_domain: OperationIdentityDomain::ReplicationUpdate,
    expected_pre_state: "verified-closure-and-current-replica-observation",
    effect: WorldMutationEffect::PublishReplicaAvailability,
    linearization_point: LinearizationPoint::ReplicaAvailabilityCommit,
    durable_record: DurableRecordKind::ReachabilityReceipt,
    uncertain_window: UncertainWindow::ReachabilityBeforeReceipt,
    reconciliation_entry: ReconciliationEntry::ReplicationReadBack,
    support: MutationSupport::Supported,
};

const IMPORT_SPEC: ContractSpec = ContractSpec {
    mutation: WorldMutationKind::Import,
    owner: WorldMutationOwner::WorldReplay,
    operation_domain: OperationIdentityDomain::CapsuleImport,
    expected_pre_state: "complete-verified-capsule-member-set",
    effect: WorldMutationEffect::PublishCapsuleAvailability,
    linearization_point: LinearizationPoint::CapsuleAvailabilityCommit,
    durable_record: DurableRecordKind::ReplayImportReceipt,
    uncertain_window: UncertainWindow::StagingBeforeAvailability,
    reconciliation_entry: ReconciliationEntry::ImportReadBack,
    support: MutationSupport::Supported,
};

const RETENTION_SPEC: ContractSpec = ContractSpec {
    mutation: WorldMutationKind::Retention,
    owner: WorldMutationOwner::WorldRetention,
    operation_domain: OperationIdentityDomain::RetentionUpdate,
    expected_pre_state: "complete-reachability-and-authorized-retention-facts",
    effect: WorldMutationEffect::PublishRetentionRoots,
    linearization_point: LinearizationPoint::RetentionRootCommit,
    durable_record: DurableRecordKind::RetentionRootInventory,
    uncertain_window: UncertainWindow::CommitBeforeResponse,
    reconciliation_entry: ReconciliationEntry::RetentionReadBack,
    support: MutationSupport::Supported,
};

const GARBAGE_COLLECTION_SPEC: ContractSpec = ContractSpec {
    mutation: WorldMutationKind::GarbageCollection,
    owner: WorldMutationOwner::WorldGarbageCollection,
    operation_domain: OperationIdentityDomain::GarbageCollectionPlan,
    expected_pre_state: "complete-current-reachability-retention-and-authority-facts",
    effect: WorldMutationEffect::PublishGarbageCollectionPlan,
    linearization_point: LinearizationPoint::GarbageCollectionPlanCommit,
    durable_record: DurableRecordKind::GarbageCollectionPlan,
    uncertain_window: UncertainWindow::PlanBeforeReceipt,
    reconciliation_entry: ReconciliationEntry::GarbageCollectionReplan,
    support: MutationSupport::Supported,
};

pub(super) fn expected_contract(mutation: WorldMutationKind) -> WorldMutationContract {
    let spec = match mutation {
        WorldMutationKind::Capture => &CAPTURE_SPEC,
        WorldMutationKind::Head => &HEAD_SPEC,
        WorldMutationKind::Promotion => &PROMOTION_SPEC,
        WorldMutationKind::Witness => &WITNESS_SPEC,
        WorldMutationKind::Outbox => &OUTBOX_SPEC,
        WorldMutationKind::Replication => &REPLICATION_SPEC,
        WorldMutationKind::Import => &IMPORT_SPEC,
        WorldMutationKind::Retention => &RETENTION_SPEC,
        WorldMutationKind::GarbageCollection => &GARBAGE_COLLECTION_SPEC,
    };
    build_contract(spec)
}

fn build_contract(spec: &ContractSpec) -> WorldMutationContract {
    WorldMutationContract {
        mutation: spec.mutation,
        owner: spec.owner,
        operation_domain: spec.operation_domain,
        expected_pre_state: spec.expected_pre_state,
        effects: vec![spec.effect],
        linearization_point: spec.linearization_point,
        durable_record: spec.durable_record,
        uncertain_window: spec.uncertain_window,
        reconciliation_entry: spec.reconciliation_entry,
        required_phases: FaultPhase::ALL.to_vec(),
        required_cases: expected_failure_cases(spec.mutation),
        support: spec.support,
    }
}
