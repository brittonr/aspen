//! Distinct-process evidence regressions.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.fabric_transport.distinct_process_evidence]
// r[verify molten.fabric_transport.cross_process_validation]
#[test]
fn matching_parent_observed_distinct_process_evidence_is_admitted() {
    let assessment = assess_distinct_process_transport_evidence(&distinct_process_evidence());
    assert!(assessment.admitted);
    assert!(assessment.issues.is_empty());
}

// r[verify molten.fabric_transport.distinct_process_evidence]
// r[verify molten.fabric_transport.cross_process_validation]
#[test]
fn same_process_child_only_stale_and_unclean_claims_are_denied() {
    let mut evidence = distinct_process_evidence();
    evidence.client.invocation_ref = evidence.listener.invocation_ref.clone();
    evidence.client.generation = REPLACEMENT_GENERATION;
    evidence.client.parent_observed_start = false;
    evidence.listener.parent_observed_exit = false;
    evidence.child_handles_distinct = false;
    evidence.handoff_observed_before_client_start = false;
    evidence.cleanup_succeeded = false;
    evidence.same_process_loopback = true;
    evidence.child_only_separation_claim = true;
    evidence.default_readback_redacted = false;
    evidence.payloads_excluded = false;
    evidence.client.automatic_retry_count = 1;
    let assessment = assess_distinct_process_transport_evidence(&evidence);
    assert!(!assessment.admitted);
    for expected in [
        DistinctProcessEvidenceIssue::DuplicateInvocation,
        DistinctProcessEvidenceIssue::GenerationMismatch,
        DistinctProcessEvidenceIssue::ParentStartMissing,
        DistinctProcessEvidenceIssue::ParentExitMissing,
        DistinctProcessEvidenceIssue::ChildHandlesNotDistinct,
        DistinctProcessEvidenceIssue::HandoffOrderInvalid,
        DistinctProcessEvidenceIssue::CleanupFailed,
        DistinctProcessEvidenceIssue::SameProcessLoopbackInsufficient,
        DistinctProcessEvidenceIssue::ChildOnlyClaimInsufficient,
        DistinctProcessEvidenceIssue::DefaultReadbackLeaksLocators,
        DistinctProcessEvidenceIssue::PayloadEvidenceLeak,
        DistinctProcessEvidenceIssue::AutomaticRetryObserved,
    ] {
        assert!(assessment.issues.contains(&expected), "missing issue {expected:?}");
    }
}
