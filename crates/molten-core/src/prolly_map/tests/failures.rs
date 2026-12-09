use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.prolly.publication.classification]
#[test]
fn a_commit_failure_on_a_mutating_phase_is_unknown() {
    for phase in [
        ProllyPortPhase::Staging,
        ProllyPortPhase::Publication,
        ProllyPortPhase::Deletion,
    ] {
        let outcome = classify_port_failure(phase, ProllyPortFailureKind::Commit);
        assert_eq!(outcome, ProllyPortFailureOutcome::Unknown, "a commit may have become durable");
        assert!(outcome.is_unknown());
    }
}

// r[verify molten.prolly.publication.classification]
#[test]
fn a_failure_before_any_mutation_is_not_unknown() {
    for phase in [
        ProllyPortPhase::Validation,
        ProllyPortPhase::Staging,
        ProllyPortPhase::Publication,
        ProllyPortPhase::Readback,
        ProllyPortPhase::Deletion,
    ] {
        for kind in [
            ProllyPortFailureKind::Read,
            ProllyPortFailureKind::Codec,
            ProllyPortFailureKind::Validation,
        ] {
            let outcome = classify_port_failure(phase, kind);
            assert!(!outcome.is_unknown(), "a {kind:?} failure in {phase:?} has a known outcome");
        }
    }
}

// r[verify molten.prolly.publication.classification]
#[test]
fn a_validation_failure_is_a_definite_rejection() {
    let outcome = classify_port_failure(ProllyPortPhase::Publication, ProllyPortFailureKind::Validation);
    assert_eq!(outcome, ProllyPortFailureOutcome::DefiniteRejection);
    assert!(!outcome.is_unknown());
}

// r[verify molten.prolly.publication.classification]
#[test]
fn a_read_or_codec_failure_before_a_mutation_did_not_apply() {
    let read = classify_port_failure(ProllyPortPhase::Publication, ProllyPortFailureKind::Read);
    assert_eq!(read, ProllyPortFailureOutcome::NotApplied);
    let codec = classify_port_failure(ProllyPortPhase::Staging, ProllyPortFailureKind::Codec);
    assert_eq!(codec, ProllyPortFailureOutcome::NotApplied);
}

// r[verify molten.prolly_map.profile]
#[test]
fn exact_profile_is_stable_and_structural_drift_fails_closed() {
    let profile = profile();
    assert!(validate_profile(&profile).is_empty());
    assert_eq!(derive_profile_ref(&profile).expect("profile ref"), profile.profile_ref);

    let mut missing_seed = profile.clone();
    missing_seed.boundary_seed_ref.clear();
    assert!(
        validate_profile(&missing_seed)
            .iter()
            .any(|issue| matches!(issue, ProllyIssue::MalformedReference(_)))
    );

    let mut bad_bounds = profile.clone();
    bad_bounds.target_node_bytes = bad_bounds.max_node_bytes;
    bad_bounds.profile_ref = derive_profile_ref(&bad_bounds).expect("drifted identity");
    assert!(validate_profile(&bad_bounds).contains(&ProllyIssue::ProfileBoundInvalid("node-bytes")));

    let mut wrong_domain = profile;
    wrong_domain.leaf_domain = "unreviewed:v1".to_string();
    wrong_domain.profile_ref = derive_profile_ref(&wrong_domain).expect("wrong domain identity");
    assert!(validate_profile(&wrong_domain).contains(&ProllyIssue::ProfileFieldMismatch("leaf-domain")));
}

// r[verify molten.prolly_map.proof_boundary]
#[test]
fn proof_obligations_are_closed_scoped_and_do_not_overclaim() {
    let obligations = standard_proof_obligations();
    assert!(validate_proof_obligations(&obligations));
    assert!(obligations.iter().any(|item| item.status == ProofObligationStatus::OpenFormal));
    assert!(
        obligations
            .iter()
            .all(|item| !item.proves_collision_impossibility && !item.proves_database_correctness)
    );
    assert_eq!(TRELLIS_PROOF_REFERENCE_REVISION.len(), GIT_REVISION_HEX_CHARS);
}
