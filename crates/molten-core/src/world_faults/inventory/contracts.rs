use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

struct ContractSpec {
    mutation: ChaosTamperKind,
    owner: ChaosTamperOwner,
    operation_domain: OperationIdentityDomain,
    expected_pre_state: &'static str,
    effect: ChaosMutationEffect,
    linearization_point: LinearizationPoint,
    durable_record: DurableRecordKind,
    uncertain_window: UncertainWindow,
    reconciliation_entry: ReconciliationEntry,
    support: TamperSupport,
}

const CAPTURE_SPEC: ContractSpec = ContractSpec {
    mutation: ChaosTamperKind::Capture,
    owner: ChaosTamperOwner::WorldCommit,
    operation_domain: OperationIdentityDomain::Capture,
    expected_pre_state: "complete-capture-inputs-and-absent-or-identical-commit",
    effect: ChaosMutationEffect::PublishImmutableCommit,
    linearization_point: LinearizationPoint::ImmutableObjectPublication,
    durable_record: DurableRecordKind::CaptureReceipt,
    uncertain_window: UncertainWindow::PublicationBeforeReceipt,
    reconciliation_entry: ReconciliationEntry::CaptureReadBack,
    support: TamperSupport::Supported,
};

const HEAD_SPEC: ContractSpec = ContractSpec {
    mutation: ChaosTamperKind::Head,
    owner: ChaosTamperOwner::WorldHead,
    operation_domain: OperationIdentityDomain::HeadTransition,
    expected_pre_state: "exact-head-and-generation-with-current-authority",
    effect: ChaosMutationEffect::CompareAndSwapHead,
    linearization_point: LinearizationPoint::HeadTransactionCommit,
    durable_record: DurableRecordKind::HeadTransitionReceipt,
    uncertain_window: UncertainWindow::CommitBeforeResponse,
    reconciliation_entry: ReconciliationEntry::HeadReadBack,
    support: TamperSupport::Supported,
};

const PROMOTION_SPEC: ContractSpec = ContractSpec {
    mutation: ChaosTamperKind::Promotion,
    owner: ChaosTamperOwner::WorldPromotion,
    operation_domain: OperationIdentityDomain::PromotionTransaction,
    expected_pre_state: "exact-head-generation-authority-and-complete-reservation-set",
    effect: ChaosMutationEffect::CommitHeadAndReservations,
    linearization_point: LinearizationPoint::PromotionTransactionCommit,
    durable_record: DurableRecordKind::PromotionAndReservationSet,
    uncertain_window: UncertainWindow::CommitBeforeResponse,
    reconciliation_entry: ReconciliationEntry::PromotionReadBack,
    support: TamperSupport::Supported,
};

const WITNESS_SPEC: ContractSpec = ContractSpec {
    mutation: ChaosTamperKind::Witness,
    owner: ChaosTamperOwner::WorldHeadWitness,
    operation_domain: OperationIdentityDomain::WitnessFinalization,
    expected_pre_state: "independent-current-witness-observation",
    effect: ChaosMutationEffect::FinalizeIndependentWitness,
    linearization_point: LinearizationPoint::WitnessRecordCommit,
    durable_record: DurableRecordKind::IndependentWitnessRecord,
    uncertain_window: UncertainWindow::CommitBeforeResponse,
    reconciliation_entry: ReconciliationEntry::WitnessReadBack,
    support: TamperSupport::UnsupportedIndependentWitness,
};

const OUTBOX_SPEC: ContractSpec = ContractSpec {
    mutation: ChaosTamperKind::Outbox,
    owner: ChaosTamperOwner::WorldPromotionOutbox,
    operation_domain: OperationIdentityDomain::EffectAttempt,
    expected_pre_state: "committed-reservation-and-durable-attempt-identity",
    effect: ChaosMutationEffect::RecordAndDispatchEffectAttempt,
    linearization_point: LinearizationPoint::AttemptRecordCommit,
    durable_record: DurableRecordKind::EffectAttemptRecord,
    uncertain_window: UncertainWindow::ExternalSubmitBeforeObservation,
    reconciliation_entry: ReconciliationEntry::AttemptRecovery,
    support: TamperSupport::Supported,
};

const REPLICATION_SPEC: ContractSpec = ContractSpec {
    mutation: ChaosTamperKind::Replication,
    owner: ChaosTamperOwner::WorldDistribution,
    operation_domain: OperationIdentityDomain::ReplicationUpdate,
    expected_pre_state: "verified-closure-and-current-replica-observation",
    effect: ChaosMutationEffect::PublishReplicaAvailability,
    linearization_point: LinearizationPoint::ReplicaAvailabilityCommit,
    durable_record: DurableRecordKind::ReachabilityReceipt,
    uncertain_window: UncertainWindow::ReachabilityBeforeReceipt,
    reconciliation_entry: ReconciliationEntry::ReplicationReadBack,
    support: TamperSupport::Supported,
};

const IMPORT_SPEC: ContractSpec = ContractSpec {
    mutation: ChaosTamperKind::Import,
    owner: ChaosTamperOwner::WorldReplay,
    operation_domain: OperationIdentityDomain::CapsuleImport,
    expected_pre_state: "complete-verified-capsule-member-set",
    effect: ChaosMutationEffect::PublishCapsuleAvailability,
    linearization_point: LinearizationPoint::CapsuleAvailabilityCommit,
    durable_record: DurableRecordKind::ReplayImportReceipt,
    uncertain_window: UncertainWindow::StagingBeforeAvailability,
    reconciliation_entry: ReconciliationEntry::ImportReadBack,
    support: TamperSupport::Supported,
};

const RETENTION_SPEC: ContractSpec = ContractSpec {
    mutation: ChaosTamperKind::Retention,
    owner: ChaosTamperOwner::WorldRetention,
    operation_domain: OperationIdentityDomain::RetentionUpdate,
    expected_pre_state: "complete-reachability-and-authorized-retention-facts",
    effect: ChaosMutationEffect::PublishRetentionRoots,
    linearization_point: LinearizationPoint::RetentionRootCommit,
    durable_record: DurableRecordKind::RetentionRootInventory,
    uncertain_window: UncertainWindow::CommitBeforeResponse,
    reconciliation_entry: ReconciliationEntry::RetentionReadBack,
    support: TamperSupport::Supported,
};

const GARBAGE_COLLECTION_SPEC: ContractSpec = ContractSpec {
    mutation: ChaosTamperKind::GarbageCollection,
    owner: ChaosTamperOwner::WorldGarbageCollection,
    operation_domain: OperationIdentityDomain::GarbageCollectionPlan,
    expected_pre_state: "complete-current-reachability-retention-and-authority-facts",
    effect: ChaosMutationEffect::PublishGarbageCollectionPlan,
    linearization_point: LinearizationPoint::GarbageCollectionPlanCommit,
    durable_record: DurableRecordKind::GarbageCollectionPlan,
    uncertain_window: UncertainWindow::PlanBeforeReceipt,
    reconciliation_entry: ReconciliationEntry::GarbageCollectionReplan,
    support: TamperSupport::Supported,
};

pub(super) fn expected_contract(mutation: ChaosTamperKind) -> ChaosMutationCovenant {
    let spec = match mutation {
        ChaosTamperKind::Capture => &CAPTURE_SPEC,
        ChaosTamperKind::Head => &HEAD_SPEC,
        ChaosTamperKind::Promotion => &PROMOTION_SPEC,
        ChaosTamperKind::Witness => &WITNESS_SPEC,
        ChaosTamperKind::Outbox => &OUTBOX_SPEC,
        ChaosTamperKind::Replication => &REPLICATION_SPEC,
        ChaosTamperKind::Import => &IMPORT_SPEC,
        ChaosTamperKind::Retention => &RETENTION_SPEC,
        ChaosTamperKind::GarbageCollection => &GARBAGE_COLLECTION_SPEC,
    };
    build_contract(spec)
}

fn build_contract(spec: &ContractSpec) -> ChaosMutationCovenant {
    ChaosMutationCovenant {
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
        required_cases: super::cases::expected_failure_scenarios(spec.mutation),
        support: spec.support,
    }
}
