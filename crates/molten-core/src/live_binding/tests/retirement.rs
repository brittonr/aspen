use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn complete_empty_inventory_retires_but_never_authorizes_deletion() {
    let snapshot = snapshot("snapshot:retired");
    let old = generation("generation:old");
    let report = classify_generation(&inventory(&snapshot, &old)).expect("complete retirement report");
    assert!(retirement_is_complete(&report));
    assert_eq!(report.decision.classification, artifact_binding_core::RetirementClassification::Retired);
    assert!(report.observation_only);
    assert!(!report.retention_authorized);
    assert!(!report.deletion_authorized);
}

#[test]
fn incomplete_and_uninstrumented_inventories_never_retire() {
    let snapshot = snapshot("snapshot:incomplete");
    let old = generation("generation:old");
    let mut incomplete = inventory(&snapshot, &old);
    incomplete.class_completeness[0].complete = false;
    let report = classify_generation(&incomplete).expect("incomplete report");
    assert_eq!(report.decision.classification, artifact_binding_core::RetirementClassification::Incomplete);
    assert!(
        diagnose_retirement(&report)
            .iter()
            .any(|diagnostic| { matches!(diagnostic, DeployDiagnostic::IncompleteRootInventory { .. }) })
    );

    let mut uninstrumented = inventory(&snapshot, &old);
    uninstrumented.instrumented = false;
    let report = classify_generation(&uninstrumented).expect("uninstrumented report");
    assert_eq!(report.decision.classification, artifact_binding_core::RetirementClassification::Incomplete);
}

#[test]
fn cycles_duplicates_and_exclusive_attribution_produce_stable_live_pin_paths() {
    let snapshot = snapshot("snapshot:live");
    let old = generation("generation:old");
    let new = generation("generation:new");
    let mut input = inventory(&snapshot, &old);
    input.roots = vec![
        root(RootSpec {
            class: ROOT_CLASS_SESSION,
            id: "session:one",
            target: "artifact:a",
        }),
        root(RootSpec {
            class: ROOT_CLASS_SESSION,
            id: "session:one",
            target: "artifact:a",
        }),
    ];
    input.edges = vec![
        artifact_binding_core::GraphEdge {
            from: artifact("artifact:a"),
            to: artifact("artifact:b"),
        },
        artifact_binding_core::GraphEdge {
            from: artifact("artifact:a"),
            to: artifact("artifact:b"),
        },
        artifact_binding_core::GraphEdge {
            from: artifact("artifact:b"),
            to: artifact("artifact:a"),
        },
    ];
    input.attributions = vec![
        artifact_binding_core::ArtifactAttribution {
            snapshot: snapshot.clone(),
            artifact: artifact("artifact:a"),
            ownership: artifact_binding_core::GenerationAttribution::Shared(vec![old.clone(), new]),
        },
        artifact_binding_core::ArtifactAttribution {
            snapshot,
            artifact: artifact("artifact:b"),
            ownership: artifact_binding_core::GenerationAttribution::Exclusive(old),
        },
    ];
    let report = classify_generation(&input).expect("live report");
    assert_eq!(report.decision.classification, artifact_binding_core::RetirementClassification::Live);
    assert_eq!(report.decision.pin_paths.len(), 1);
    assert_eq!(
        report.decision.pin_paths[0]
            .artifacts
            .iter()
            .map(artifact_binding_core::ArtifactId::as_str)
            .collect::<Vec<_>>(),
        vec!["artifact:a", "artifact:b"]
    );
    assert!(diagnose_retirement(&report).iter().any(|diagnostic| {
        matches!(diagnostic, DeployDiagnostic::LivePinPath { target, .. } if target == "artifact:b")
    }));
}

#[test]
fn shared_artifacts_can_retire_and_malformed_sharing_is_unknown() {
    let snapshot = snapshot("snapshot:shared");
    let old = generation("generation:old");
    let new = generation("generation:new");
    let mut shared = inventory(&snapshot, &old);
    shared.roots = vec![root(RootSpec {
        class: ROOT_CLASS_ROLLBACK_RETENTION,
        id: "retention:shared",
        target: "artifact:shared",
    })];
    shared.attributions = vec![artifact_binding_core::ArtifactAttribution {
        snapshot: snapshot.clone(),
        artifact: artifact("artifact:shared"),
        ownership: artifact_binding_core::GenerationAttribution::Shared(vec![old.clone(), new]),
    }];
    let report = classify_generation(&shared).expect("shared report");
    assert_eq!(report.decision.classification, artifact_binding_core::RetirementClassification::Retired);

    shared.attributions[0].ownership = artifact_binding_core::GenerationAttribution::Shared(vec![old.clone(), old]);
    let report = classify_generation(&shared).expect("malformed sharing report");
    assert_eq!(report.decision.classification, artifact_binding_core::RetirementClassification::Unknown);
    assert!(diagnose_retirement(&report).contains(&DeployDiagnostic::AmbiguousAttribution));
}
