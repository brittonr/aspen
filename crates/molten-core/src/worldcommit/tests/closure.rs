use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn bundle_reports_first_missing_root_and_parent_cycles() {
    // r[verify molten.world_commit.restore]
    // r[verify molten.world_commit.verification]
    let plan = plan_record(&logical_request()).expect("capture plan");
    let commit_ref = identify_revision(b"subject").expect("subject ref");
    let parent_ref = identify_revision(b"parent").expect("parent ref");
    let mut request = complete_closure(commit_ref.clone(), plan.core);
    request.core.parents.push(parent_ref.clone());
    request.roots.remove(0);
    request.parent_graph.push(ParentClosureObservation {
        commit_ref: parent_ref,
        parents: vec![commit_ref],
        object_present: true,
    });

    let report = validate_closure(&request);

    assert!(!report.complete);
    assert_eq!(report.first_missing_root, Some(RootKind::Artifact));
    assert!(report.issues.contains(&ClosureError::MissingRootObject(RootKind::Artifact)));
    assert!(report.issues.iter().any(|issue| matches!(issue, ClosureError::ParentCycle(_))));
}

fn parent_observation(commit_ref: &WorldCommitRef, parents: &[&WorldCommitRef]) -> ParentClosureObservation {
    ParentClosureObservation {
        commit_ref: commit_ref.clone(),
        parents: parents.iter().map(|parent| (*parent).clone()).collect(),
        object_present: true,
    }
}

/// Subject `S` with a diamond ancestry `S -> {L, R}`, `L -> B`, `R -> B`.
fn diamond_bundle() -> ClosureRequest {
    let plan = plan_record(&logical_request()).expect("capture plan");
    let subject = identify_revision(b"diamond-subject").expect("subject ref");
    let left = identify_revision(b"diamond-left").expect("left ref");
    let right = identify_revision(b"diamond-right").expect("right ref");
    let base = identify_revision(b"diamond-base").expect("base ref");
    let mut request = complete_closure(subject, plan.core);
    request.core.parents = vec![left.clone(), right.clone()];
    request.parent_graph = vec![
        parent_observation(&left, &[&base]),
        parent_observation(&right, &[&base]),
        parent_observation(&base, &[]),
    ];
    request
}

#[test]
fn bundle_accepts_valid_diamond_ancestry() {
    // r[verify molten.world_commit.merge_conservative_precedence_and_full_graph_closure]
    let request = diamond_bundle();
    let report = validate_closure(&request);
    assert!(report.complete, "diamond ancestry is a complete closure: {:?}", report.issues);
    assert!(report.issues.is_empty());
}

#[test]
fn bundle_rejects_detached_cycle_and_unreachable_observations() {
    // r[verify molten.world_commit.merge_conservative_precedence_and_full_graph_closure]
    let mut detached = diamond_bundle();
    let cycle_x = identify_revision(b"detached-x").expect("x ref");
    let cycle_y = identify_revision(b"detached-y").expect("y ref");
    detached.parent_graph.push(parent_observation(&cycle_x, &[&cycle_y]));
    detached.parent_graph.push(parent_observation(&cycle_y, &[&cycle_x]));
    let report = validate_closure(&detached);
    assert!(!report.complete);
    assert!(report.issues.iter().any(|issue| matches!(issue, ClosureError::ParentCycle(_))));
    for detached_ref in [&cycle_x, &cycle_y] {
        assert!(
            report
                .issues
                .contains(&ClosureError::UnreachableParentObservation(detached_ref.as_str().to_string()))
        );
    }
    assert!(!report.issues.iter().any(|issue| matches!(issue, ClosureError::MissingParentObservation(_))));

    let mut orphaned = diamond_bundle();
    let orphan = identify_revision(b"orphan").expect("orphan ref");
    orphaned.parent_graph.push(parent_observation(&orphan, &[]));
    let report = validate_closure(&orphaned);
    assert!(!report.complete);
    assert_eq!(report.issues, vec![ClosureError::UnreachableParentObservation(orphan.as_str().to_string())]);
}
