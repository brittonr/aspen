use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.fabric_boundary.fabric_identity]
// r[verify molten.fabric_boundary.mechanism_semantics_separation]
// r[verify molten.fabric_boundary.non_claims]
#[test]
fn workload_neutral_boundary_accepts_mechanisms_without_workload_semantics() {
    let report = validate_fabric_boundary(&default_fabric_boundary_descriptor()).expect("valid fabric boundary");

    assert_eq!(report.identity, FabricIdentity::WorkloadNeutralDistributedSystemsFabric);
    assert_eq!(report.mechanisms, REQUIRED_FABRIC_MECHANISMS);
    assert_eq!(report.non_claims, REQUIRED_FABRIC_NON_CLAIMS);
}

// r[verify molten.fabric_boundary.mechanism_semantics_separation]
// r[verify molten.fabric_boundary.non_claims]
#[test]
fn boundary_rejects_database_identity_semantic_leakage_and_missing_non_claim() {
    let mut descriptor = default_fabric_boundary_descriptor();
    descriptor.identity = FabricIdentity::DatabaseFramework;
    descriptor.core_owned_semantics = vec![WorkloadSemantic::TransactionIsolation];
    descriptor.non_claims.retain(|claim| *claim != FabricNonClaim::DatabaseCorrectness);

    let issues = validate_fabric_boundary(&descriptor).expect_err("semantic leakage must deny");

    assert!(issues.contains(&FabricBoundaryIssue::WrongIdentity(FabricIdentity::DatabaseFramework)));
    assert!(
        issues.contains(&FabricBoundaryIssue::ExtensionSemanticOwnedByCore(WorkloadSemantic::TransactionIsolation))
    );
    assert!(issues.contains(&FabricBoundaryIssue::MissingNonClaim(FabricNonClaim::DatabaseCorrectness)));
}

// r[verify molten.fabric_boundary.mechanism_semantics_separation]
#[test]
fn boundary_reports_every_issue_in_check_order() {
    let mut descriptor = default_fabric_boundary_descriptor();
    descriptor.identity = FabricIdentity::DatabaseFramework;
    descriptor.mechanisms.push(FabricMechanism::Lifecycle);
    descriptor.core_owned_semantics = vec![WorkloadSemantic::TransactionIsolation];
    descriptor.non_claims.retain(|claim| *claim != FabricNonClaim::DatabaseCorrectness);

    assert_eq!(
        validate_fabric_boundary(&descriptor),
        Err(vec![
            FabricBoundaryIssue::WrongIdentity(FabricIdentity::DatabaseFramework),
            FabricBoundaryIssue::DuplicateMechanism,
            FabricBoundaryIssue::ExtensionSemanticOwnedByCore(WorkloadSemantic::TransactionIsolation),
            FabricBoundaryIssue::MissingNonClaim(FabricNonClaim::DatabaseCorrectness),
        ])
    );
}
