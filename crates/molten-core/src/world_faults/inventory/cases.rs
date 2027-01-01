use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const CAPTURE_CASES: &[RequiredFailureCase] = &[
    RequiredFailureCase::TornRecord,
    RequiredFailureCase::DuplicateSubmission,
    RequiredFailureCase::MissingObject,
    RequiredFailureCase::CorruptRecord,
    RequiredFailureCase::ContradictoryObservation,
    RequiredFailureCase::FaultCoverageOverclaim,
];

const HEAD_CASES: &[RequiredFailureCase] = &[
    RequiredFailureCase::TornRecord,
    RequiredFailureCase::StalePlan,
    RequiredFailureCase::CorruptRecord,
    RequiredFailureCase::GenerationRace,
    RequiredFailureCase::RollbackWithoutWitness,
    RequiredFailureCase::ContradictoryObservation,
    RequiredFailureCase::FaultCoverageOverclaim,
];

const PROMOTION_CASES: &[RequiredFailureCase] = &[
    RequiredFailureCase::TornRecord,
    RequiredFailureCase::LostResponse,
    RequiredFailureCase::DuplicateSubmission,
    RequiredFailureCase::StalePlan,
    RequiredFailureCase::CorruptRecord,
    RequiredFailureCase::GenerationRace,
    RequiredFailureCase::EffectUncertainty,
    RequiredFailureCase::ContradictoryObservation,
    RequiredFailureCase::FaultCoverageOverclaim,
];

const WITNESS_CASES: &[RequiredFailureCase] = &[
    RequiredFailureCase::CorruptRecord,
    RequiredFailureCase::RollbackWithoutWitness,
    RequiredFailureCase::ContradictoryObservation,
    RequiredFailureCase::FaultCoverageOverclaim,
];

const OUTBOX_CASES: &[RequiredFailureCase] = &[
    RequiredFailureCase::LostResponse,
    RequiredFailureCase::DuplicateSubmission,
    RequiredFailureCase::CorruptRecord,
    RequiredFailureCase::EffectUncertainty,
    RequiredFailureCase::ContradictoryObservation,
    RequiredFailureCase::FaultCoverageOverclaim,
];

const REPLICATION_AND_IMPORT_CASES: &[RequiredFailureCase] = &[
    RequiredFailureCase::TornRecord,
    RequiredFailureCase::DuplicateSubmission,
    RequiredFailureCase::MissingObject,
    RequiredFailureCase::CorruptRecord,
    RequiredFailureCase::ContradictoryObservation,
    RequiredFailureCase::FaultCoverageOverclaim,
];

const RETENTION_CASES: &[RequiredFailureCase] = &[
    RequiredFailureCase::StalePlan,
    RequiredFailureCase::CorruptRecord,
    RequiredFailureCase::UnsafeCleanup,
    RequiredFailureCase::ContradictoryObservation,
    RequiredFailureCase::FaultCoverageOverclaim,
];

const GARBAGE_COLLECTION_CASES: &[RequiredFailureCase] = &[
    RequiredFailureCase::StalePlan,
    RequiredFailureCase::MissingObject,
    RequiredFailureCase::CorruptRecord,
    RequiredFailureCase::UnsafeCleanup,
    RequiredFailureCase::ContradictoryObservation,
    RequiredFailureCase::FaultCoverageOverclaim,
];

pub(super) fn expected_failure_scenarios(mutation: ChaosTamperKind) -> Vec<RequiredFailureCase> {
    match mutation {
        ChaosTamperKind::Capture => CAPTURE_CASES,
        ChaosTamperKind::Head => HEAD_CASES,
        ChaosTamperKind::Promotion => PROMOTION_CASES,
        ChaosTamperKind::Witness => WITNESS_CASES,
        ChaosTamperKind::Outbox => OUTBOX_CASES,
        ChaosTamperKind::Replication | ChaosTamperKind::Import => REPLICATION_AND_IMPORT_CASES,
        ChaosTamperKind::Retention => RETENTION_CASES,
        ChaosTamperKind::GarbageCollection => GARBAGE_COLLECTION_CASES,
    }
    .to_vec()
}
