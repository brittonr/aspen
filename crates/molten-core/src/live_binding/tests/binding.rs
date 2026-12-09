use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn exact_sources_and_all_product_gates_produce_non_publishing_plan() {
    let pins = validate_source_pins(&SourcePinObservation {
        artifact_binding_source: ARTIFACT_BINDING_SOURCE.to_string(),
        artifact_binding_revision: ARTIFACT_BINDING_REVISION.to_string(),
        kamacite_source: KAMACITE_SEMANTIC_SOURCE.to_string(),
        kamacite_revision: KAMACITE_SEMANTIC_REVISION.to_string(),
    });
    assert!(pins.release_eligible);

    let plan = plan_molten_cutover(&MoltenCutoverRequest {
        transition: transition(),
        gates: admitted_gates(),
    })
    .expect("admitted cutover plan");
    assert_eq!(plan.shared_plan.successor.target.as_str(), "artifact:new");
    assert!(!plan.publication_authorized);
    assert!(plan.non_claims.iter().any(|claim| claim.contains("not publication")));
}

#[test]
fn source_drift_stale_cas_and_missing_product_gate_fail_closed() {
    let pins = validate_source_pins(&SourcePinObservation {
        artifact_binding_source: ARTIFACT_BINDING_SOURCE.to_string(),
        artifact_binding_revision: "wrong-revision".to_string(),
        kamacite_source: KAMACITE_SEMANTIC_SOURCE.to_string(),
        kamacite_revision: KAMACITE_SEMANTIC_REVISION.to_string(),
    });
    assert!(!pins.release_eligible);

    let mut stale = transition();
    stale.expected.revision = artifact_binding_core::BindingRevision::new(STALE_REVISION);
    let error = artifact_binding_core::plan_transition(&stale).expect_err("stale compare-and-swap denied");
    assert!(matches!(error, artifact_binding_core::TransitionError::StaleRevision { .. }));
    assert_eq!(diagnose_transition(&error), vec![DeployDiagnostic::StaleCompareAndSwap]);

    let mut gates = admitted_gates();
    gates.authority_admitted = false;
    assert_eq!(
        plan_molten_cutover(&MoltenCutoverRequest {
            transition: transition(),
            gates,
        }),
        Err(LiveBindingError::ProductGateDenied {
            gate: "authority-admitted"
        })
    );
}

#[test]
fn each_unit_resolves_once_and_old_work_stays_pinned() {
    let old_snapshot = snapshot("snapshot:old");
    let new_snapshot = snapshot("snapshot:new");
    let old = resolve_system_extension_callback(&SystemExtensionCallbackInput {
        profile: SYSTEM_EXTENSION_LATE_BINDING_PILOT_PROFILE.to_string(),
        resolution: UnitResolutionInput {
            boundary: UnitBoundary::CallbackPass,
            request: artifact_binding_core::ResolutionRequest::LateBound(artifact_binding_core::LateBoundRequest {
                key: key(),
                expected_snapshot: old_snapshot.clone(),
                expected_revision: Some(artifact_binding_core::BindingRevision::new(CURRENT_REVISION)),
            }),
            snapshot: Some(artifact_binding_core::BindingSnapshot {
                id: old_snapshot.clone(),
                bindings: vec![current_binding(&old_snapshot, "artifact:old")],
            }),
            closures: vec![ArtifactDependencyClosure {
                artifact: artifact("artifact:old"),
                dependencies: vec![artifact("artifact:shared"), artifact("artifact:old-dependency")],
            }],
            nested_lookup: false,
            nested_late_binding_declared: false,
        },
    })
    .expect("old system-extension callback resolution");

    let mut new_binding = current_binding(&new_snapshot, "artifact:new");
    new_binding.revision = artifact_binding_core::BindingRevision::new(NEXT_REVISION);
    let new = resolve_unit_once(&UnitResolutionInput {
        boundary: UnitBoundary::CallbackPass,
        request: artifact_binding_core::ResolutionRequest::LateBound(artifact_binding_core::LateBoundRequest {
            key: key(),
            expected_snapshot: new_snapshot.clone(),
            expected_revision: Some(artifact_binding_core::BindingRevision::new(NEXT_REVISION)),
        }),
        snapshot: Some(artifact_binding_core::BindingSnapshot {
            id: new_snapshot.clone(),
            bindings: vec![new_binding],
        }),
        closures: vec![ArtifactDependencyClosure {
            artifact: artifact("artifact:new"),
            dependencies: vec![artifact("artifact:new-dependency"), artifact("artifact:shared")],
        }],
        nested_lookup: false,
        nested_late_binding_declared: false,
    })
    .expect("new unit resolution");

    assert_eq!(old.shared_resolution.target.as_str(), "artifact:old");
    assert_eq!(new.shared_resolution.target.as_str(), "artifact:new");
    assert_eq!(old.shared_resolution.snapshot, old_snapshot);
    assert_eq!(new.shared_resolution.snapshot, new_snapshot);
}

#[test]
fn implicit_nested_lookup_and_missing_closure_are_denied() {
    let snapshot = snapshot("snapshot:nested");
    let base = UnitResolutionInput {
        boundary: UnitBoundary::Request,
        request: artifact_binding_core::ResolutionRequest::LateBound(artifact_binding_core::LateBoundRequest {
            key: key(),
            expected_snapshot: snapshot.clone(),
            expected_revision: None,
        }),
        snapshot: Some(artifact_binding_core::BindingSnapshot {
            id: snapshot.clone(),
            bindings: vec![current_binding(&snapshot, "artifact:old")],
        }),
        closures: vec![ArtifactDependencyClosure {
            artifact: artifact("artifact:old"),
            dependencies: Vec::new(),
        }],
        nested_lookup: true,
        nested_late_binding_declared: false,
    };
    assert_eq!(resolve_unit_once(&base), Err(LiveBindingError::ImplicitNestedLateBinding));
    assert_eq!(
        resolve_system_extension_callback(&SystemExtensionCallbackInput {
            profile: "native-uninstrumented".to_string(),
            resolution: base.clone(),
        }),
        Err(LiveBindingError::UnsupportedLateBindingProfile)
    );

    let mut missing = base;
    missing.nested_lookup = false;
    missing.closures.clear();
    assert_eq!(resolve_unit_once(&missing), Err(LiveBindingError::MissingDependencyClosure));
}
