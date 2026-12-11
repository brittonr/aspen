use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.fabric_boundary.reference_system_exit_criteria]
#[test]
fn three_reference_systems_use_ports_and_keep_semantics_extension_owned() {
    let summary = validate_reference_system_matrices(&default_reference_system_matrices())
        .expect("reference systems satisfy the fabric boundary");

    assert_eq!(summary.matrices.len(), REFERENCE_SYSTEM_COUNT);
    for system in REQUIRED_REFERENCE_SYSTEMS {
        let matrix = summary.matrices.iter().find(|matrix| matrix.system == system).expect("required reference matrix");
        assert!(matrix.ambient_accesses.is_empty());
        for capability in BASE_REFERENCE_CAPABILITIES {
            assert!(matrix.capabilities.contains(&capability));
        }
        assert!(matrix.semantics.iter().all(|semantic| semantic.owner == SemanticOwner::SystemExtension));
    }
}

// r[verify molten.fabric_boundary.reference_system_exit_criteria]
// r[verify molten.fabric_boundary.mechanism_semantics_separation]
#[test]
fn reference_matrix_reports_missing_port_ambient_bypass_and_semantic_leakage() {
    let mut matrices = default_reference_system_matrices();
    let matrix = matrices.first_mut().expect("transactional matrix");
    matrix.capabilities.retain(|capability| *capability != crate::fabric::FabricPortClass::Simulation);
    matrix.ambient_accesses.push("std.fs.direct".to_string());
    let semantic = matrix.semantics.first_mut().expect("transaction semantic");
    semantic.owner = SemanticOwner::FabricCore;

    let issues = validate_reference_system_matrices(&matrices).expect_err("boundary bypass must deny");

    assert!(issues.contains(&ReferenceMatrixIssue::MissingCapability {
        system: ReferenceSystemKind::TransactionalKeyValue,
        capability: crate::fabric::FabricPortClass::Simulation,
    }));
    assert!(issues.contains(&ReferenceMatrixIssue::AmbientAccessBypass {
        system: ReferenceSystemKind::TransactionalKeyValue,
        access: "std.fs.direct".to_string(),
    }));
    assert!(issues.contains(&ReferenceMatrixIssue::SemanticLeakedIntoCore {
        system: ReferenceSystemKind::TransactionalKeyValue,
        semantic: ReferenceSemantic::TransactionIsolation,
    }));
}

// r[verify molten.fabric_boundary.reference_system_exit_criteria]
#[test]
fn reference_suite_rejects_missing_service_class() {
    let mut matrices = default_reference_system_matrices();
    matrices.retain(|matrix| matrix.system != ReferenceSystemKind::ReplicatedLog);

    let issues = validate_reference_system_matrices(&matrices).expect_err("missing reference class must deny");

    assert!(issues.contains(&ReferenceMatrixIssue::MissingSystem(ReferenceSystemKind::ReplicatedLog)));
}

// r[verify molten.fabric_boundary.reference_system_exit_criteria]
#[test]
fn repeated_system_reports_each_duplicate_semantic_once() {
    let mut matrices = default_reference_system_matrices();
    let first = matrices.first_mut().expect("transactional matrix");
    let repeated = first.semantics.first().copied().expect("transaction semantic");
    first.semantics.push(repeated);
    let copy = first.clone();
    matrices.push(copy);

    assert_eq!(
        validate_reference_system_matrices(&matrices),
        Err(vec![
            ReferenceMatrixIssue::DuplicateSystem(ReferenceSystemKind::TransactionalKeyValue),
            ReferenceMatrixIssue::DuplicateSemantic {
                system: ReferenceSystemKind::TransactionalKeyValue,
                semantic: ReferenceSemantic::TransactionIsolation,
            },
        ])
    );
}
