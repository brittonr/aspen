use super::*;
use crate::accumulate::VecSink;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub fn default_reference_system_matrices() -> Vec<ReferenceSystemMatrix> {
    vec![
        reference_matrix(ReferenceSystemKind::TransactionalKeyValue, &[
            ReferenceSemantic::TransactionIsolation,
            ReferenceSemantic::ConflictResolution,
        ]),
        reference_matrix(ReferenceSystemKind::ReplicatedLog, &[
            ReferenceSemantic::ConsumerOffsets,
            ReferenceSemantic::LogRetention,
        ]),
        reference_matrix(ReferenceSystemKind::DistributedScheduler, &[
            ReferenceSemantic::SchedulingPolicy,
            ReferenceSemantic::TaskOwnership,
        ]),
    ]
}

// r[impl molten.fabric_boundary.reference_system_exit_criteria]
// r[impl molten.fabric_boundary.mechanism_semantics_separation]
// r[impl molten.fabric_boundary.non_claims]
pub fn validate_reference_system_matrices(
    matrices: &[ReferenceSystemMatrix],
) -> Result<ReferenceMatrixSummary, Vec<ReferenceMatrixIssue>> {
    let mut issues = Vec::new();
    // `DuplicateSemantic` is reported once per system and semantic across every matrix, so a
    // repeated system does not repeat the issue.
    let mut reported_duplicates = alloc::collections::BTreeSet::new();
    validate_matrix_set(matrices, &mut issues);
    for matrix in matrices {
        validate_matrix(matrix, &mut issues, &mut reported_duplicates);
    }
    if !issues.is_empty() {
        return Err(issues);
    }

    let mut normalized = matrices.iter().cloned().map(normalize_matrix).collect::<Vec<_>>();
    normalized.sort_by_key(|matrix| matrix.system);
    Ok(ReferenceMatrixSummary { matrices: normalized })
}

fn reference_matrix(system: ReferenceSystemKind, semantics: &[ReferenceSemantic]) -> ReferenceSystemMatrix {
    ReferenceSystemMatrix {
        schema: FABRIC_REFERENCE_MATRIX_SCHEMA.to_string(),
        system,
        capabilities: vec![
            crate::fabric::FabricPortClass::Authority,
            crate::fabric::FabricPortClass::Transport,
            crate::fabric::FabricPortClass::DurableState,
            crate::fabric::FabricPortClass::Time,
            crate::fabric::FabricPortClass::Scheduling,
            crate::fabric::FabricPortClass::Membership,
            crate::fabric::FabricPortClass::Placement,
            crate::fabric::FabricPortClass::Consistency,
            crate::fabric::FabricPortClass::Supervision,
            crate::fabric::FabricPortClass::Policy,
            crate::fabric::FabricPortClass::Resources,
            crate::fabric::FabricPortClass::Simulation,
            crate::fabric::FabricPortClass::Evidence,
        ],
        semantics: semantics
            .iter()
            .map(|semantic| SemanticOwnership {
                semantic: *semantic,
                owner: SemanticOwner::SystemExtension,
            })
            .collect(),
        ambient_accesses: Vec::new(),
        non_claims: crate::fabric::REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
    }
}

fn validate_matrix_set(matrices: &[ReferenceSystemMatrix], issues: &mut impl VecSink<ReferenceMatrixIssue>) {
    if matrices.len() > crate::fabric::MAX_FABRIC_COLLECTION_ITEMS {
        issues.push_item(ReferenceMatrixIssue::TooManyMatrices {
            actual: matrices.len(),
            maximum: crate::fabric::MAX_FABRIC_COLLECTION_ITEMS,
        });
    }
    let systems = matrices.iter().map(|matrix| matrix.system).collect::<Vec<_>>();
    for system in REQUIRED_REFERENCE_SYSTEMS {
        let count = systems.iter().filter(|candidate| **candidate == system).count();
        if count == 0 {
            issues.push_item(ReferenceMatrixIssue::MissingSystem(system));
        }
        if count > 1 {
            issues.push_item(ReferenceMatrixIssue::DuplicateSystem(system));
        }
    }
}

fn validate_matrix(
    matrix: &ReferenceSystemMatrix,
    issues: &mut impl VecSink<ReferenceMatrixIssue>,
    reported_duplicates: &mut alloc::collections::BTreeSet<(ReferenceSystemKind, ReferenceSemantic)>,
) {
    if matrix.schema != FABRIC_REFERENCE_MATRIX_SCHEMA {
        issues.push_item(ReferenceMatrixIssue::SchemaMismatch {
            system: matrix.system,
            actual: matrix.schema.clone(),
            expected: FABRIC_REFERENCE_MATRIX_SCHEMA.to_string(),
        });
    }
    validate_capabilities(matrix, issues);
    validate_semantics(matrix, issues, reported_duplicates);
    validate_ambient_access(matrix, issues);
    validate_matrix_non_claims(matrix, issues);
}

fn validate_capabilities(matrix: &ReferenceSystemMatrix, issues: &mut impl VecSink<ReferenceMatrixIssue>) {
    if matrix.capabilities.len() > crate::fabric::MAX_FABRIC_COLLECTION_ITEMS {
        issues.push_item(ReferenceMatrixIssue::TooManyCapabilities {
            system: matrix.system,
            actual: matrix.capabilities.len(),
            maximum: crate::fabric::MAX_FABRIC_COLLECTION_ITEMS,
        });
    }
    if crate::fabric::has_duplicates(&matrix.capabilities) {
        issues.push_item(ReferenceMatrixIssue::DuplicateCapability(matrix.system));
    }
    for capability in BASE_REFERENCE_CAPABILITIES {
        if !matrix.capabilities.contains(&capability) {
            issues.push_item(ReferenceMatrixIssue::MissingCapability {
                system: matrix.system,
                capability,
            });
        }
    }
    debug_assert!(!BASE_REFERENCE_CAPABILITIES.is_empty());
    debug_assert!(crate::fabric::MAX_FABRIC_COLLECTION_ITEMS >= BASE_REFERENCE_CAPABILITIES.len());
}

fn validate_semantics(
    matrix: &ReferenceSystemMatrix,
    issues: &mut impl VecSink<ReferenceMatrixIssue>,
    reported_duplicates: &mut alloc::collections::BTreeSet<(ReferenceSystemKind, ReferenceSemantic)>,
) {
    if matrix.semantics.len() > crate::fabric::MAX_FABRIC_COLLECTION_ITEMS {
        issues.push_item(ReferenceMatrixIssue::TooManySemantics {
            system: matrix.system,
            actual: matrix.semantics.len(),
            maximum: crate::fabric::MAX_FABRIC_COLLECTION_ITEMS,
        });
    }
    let semantics = matrix.semantics.iter().map(|ownership| ownership.semantic).collect::<Vec<_>>();
    for semantic in &semantics {
        if semantics.iter().filter(|candidate| *candidate == semantic).count() > 1
            && reported_duplicates.insert((matrix.system, *semantic))
        {
            issues.push_item(ReferenceMatrixIssue::DuplicateSemantic {
                system: matrix.system,
                semantic: *semantic,
            });
        }
    }
    let expected = expected_semantic(matrix.system);
    if !matrix
        .semantics
        .iter()
        .any(|ownership| ownership.semantic == expected && ownership.owner == SemanticOwner::SystemExtension)
    {
        issues.push_item(ReferenceMatrixIssue::MissingExtensionSemantic {
            system: matrix.system,
            semantic: expected,
        });
    }
    for ownership in &matrix.semantics {
        if ownership.owner == SemanticOwner::FabricCore {
            issues.push_item(ReferenceMatrixIssue::SemanticLeakedIntoCore {
                system: matrix.system,
                semantic: ownership.semantic,
            });
        }
    }
    debug_assert_eq!(semantics.len(), matrix.semantics.len());
    debug_assert!(matrix.semantics.iter().all(|ownership| semantics.contains(&ownership.semantic)));
}

fn validate_ambient_access(matrix: &ReferenceSystemMatrix, issues: &mut impl VecSink<ReferenceMatrixIssue>) {
    if matrix.ambient_accesses.len() > crate::fabric::MAX_FABRIC_COLLECTION_ITEMS {
        issues.push_item(ReferenceMatrixIssue::TooManyAmbientAccesses {
            system: matrix.system,
            actual: matrix.ambient_accesses.len(),
            maximum: crate::fabric::MAX_FABRIC_COLLECTION_ITEMS,
        });
    }
    for access in &matrix.ambient_accesses {
        issues.push_item(ReferenceMatrixIssue::AmbientAccessBypass {
            system: matrix.system,
            access: access.clone(),
        });
    }
}

fn validate_matrix_non_claims(matrix: &ReferenceSystemMatrix, issues: &mut impl VecSink<ReferenceMatrixIssue>) {
    if crate::fabric::has_duplicates(&matrix.non_claims) {
        issues.push_item(ReferenceMatrixIssue::DuplicateNonClaim(matrix.system));
    }
    crate::fabric::validate_required_non_claims(&matrix.non_claims, |missing| {
        issues.push_item(ReferenceMatrixIssue::MissingNonClaim {
            system: matrix.system,
            non_claim: missing,
        });
    });
}

const fn expected_semantic(system: ReferenceSystemKind) -> ReferenceSemantic {
    match system {
        ReferenceSystemKind::TransactionalKeyValue => ReferenceSemantic::TransactionIsolation,
        ReferenceSystemKind::ReplicatedLog => ReferenceSemantic::ConsumerOffsets,
        ReferenceSystemKind::DistributedScheduler => ReferenceSemantic::SchedulingPolicy,
    }
}

fn normalize_matrix(mut matrix: ReferenceSystemMatrix) -> ReferenceSystemMatrix {
    matrix.capabilities.sort();
    matrix.semantics.sort();
    matrix.ambient_accesses.sort();
    matrix.non_claims.sort();
    matrix
}
