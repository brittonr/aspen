/// One input substitution and the issue validation must report for it.
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
type SubstitutionCase = (fn(&mut super::super::domain::CurrentnessInput), super::super::domain::WitnessIssue);

// r[verify molten.world_witness.verification]
#[test]
fn admitted_checkpoint_advances_and_repeated_current_read_is_bounded() {
    let mut input = super::support::input();
    let admitted = super::super::validation::validate_committed_currentness(&input).unwrap();
    let highest = admitted.highest.unwrap();
    assert_eq!(highest.subject, input.subject);
    input.retained = super::super::domain::RetainedWitnessState::Present(highest.clone());
    super::support::observation(&mut input).consistency.predecessor = Some(highest.checkpoint.checkpoint_id);
    assert_eq!(super::super::validation::validate_currentness(&input).unwrap().profile, input.selected_profile);
    input.now = 111;
    assert_eq!(
        super::super::validation::validate_currentness(&input),
        Err(super::super::domain::WitnessIssue::StaleCheckpoint)
    );
}

// r[verify molten.world_witness.currentness]
#[test]
fn provider_domain_generation_and_operation_substitution_are_denied() {
    let cases: [SubstitutionCase; 5] = [
        (
            |i| super::support::observation(i).contract.source_revision = "substitute".into(),
            super::super::domain::WitnessIssue::ProviderSubstitution,
        ),
        (
            |i| {
                super::support::observation(i).append.subject.branch_id =
                    crate::world_head::WorldBranchId::new("other").unwrap()
            },
            super::super::domain::WitnessIssue::DomainSubstitution,
        ),
        (
            |i| super::support::observation(i).inclusion.subject.generation += 1,
            super::super::domain::WitnessIssue::DomainSubstitution,
        ),
        (
            |i| {
                super::support::observation(i).current_head.subject.claim_ref =
                    crate::world_head::WorldHeadClaimRef::new(super::support::reference("other")).unwrap()
            },
            super::super::domain::WitnessIssue::DomainSubstitution,
        ),
        (
            |i| super::support::observation(i).append.operation_id = super::support::reference("other-operation"),
            super::super::domain::WitnessIssue::OperationSubstitution,
        ),
    ];
    for (mutate, expected) in cases {
        let mut input = super::support::input();
        mutate(&mut input);
        assert_eq!(super::super::validation::validate_currentness(&input), Err(expected));
    }
}

// r[verify molten.world_witness.verification]
#[test]
fn invalid_proofs_quorum_currentness_and_checkpoint_are_denied() {
    let cases: [SubstitutionCase; 7] = [
        (
            |i| super::support::observation(i).inclusion.verified = false,
            super::super::domain::WitnessIssue::InvalidInclusion,
        ),
        (
            |i| super::support::observation(i).consistency.verified = false,
            super::super::domain::WitnessIssue::FailedConsistency,
        ),
        (
            |i| super::support::observation(i).checkpoint.signature_verified = false,
            super::super::domain::WitnessIssue::InvalidCheckpoint,
        ),
        (
            |i| super::support::observation(i).quorum.witnesses.clear(),
            super::super::domain::WitnessIssue::InsufficientQuorum,
        ),
        (
            |i| {
                super::support::observation(i).quorum.witnesses.insert("other".into());
            },
            super::super::domain::WitnessIssue::InsufficientQuorum,
        ),
        (
            |i| super::support::observation(i).current_head.verified = false,
            super::super::domain::WitnessIssue::MissingCurrentness,
        ),
        (
            |i| super::support::observation(i).checkpoint.observed_at = 106,
            super::super::domain::WitnessIssue::StaleCheckpoint,
        ),
    ];
    for (mutate, expected) in cases {
        let mut input = super::support::input();
        mutate(&mut input);
        assert_eq!(super::super::validation::validate_currentness(&input), Err(expected));
    }
}

// r[verify molten.world_witness.profiles]
#[test]
fn strongest_retained_assurance_cannot_be_reset_or_downgraded() {
    let mut input = super::support::input();
    let highest = super::super::validation::validate_currentness(&input).unwrap().highest.unwrap();
    input.retained = super::super::domain::RetainedWitnessState::Missing;
    assert_eq!(
        super::super::validation::validate_currentness(&input),
        Err(super::super::domain::WitnessIssue::MissingHighestState)
    );
    input.retained = super::super::domain::RetainedWitnessState::Present(highest);
    input.selected_profile = super::super::domain::AssuranceProfile::LocalGenerationV1;
    input.policy.required_profile = super::super::domain::AssuranceProfile::LocalGenerationV1;
    assert_eq!(
        super::super::validation::validate_currentness(&input),
        Err(super::super::domain::WitnessIssue::ProfileDowngrade)
    );
    input.retained = super::super::domain::RetainedWitnessState::Empty;
    input.observation = None;
    input.local_generation = 3;
    assert_eq!(
        super::super::validation::validate_currentness(&input),
        Err(super::super::domain::WitnessIssue::StaleGeneration)
    );
    input.local_generation = 2;
    assert_eq!(super::super::validation::validate_currentness(&input).unwrap().highest, None);
    input.policy.required_profile = super::super::domain::AssuranceProfile::IndependentWitnessV1;
    assert_eq!(
        super::super::validation::validate_currentness(&input),
        Err(super::super::domain::WitnessIssue::ProfileDowngrade)
    );
}

// r[verify molten.world_witness.verification]
#[test]
fn whole_store_rollback_and_checkpoint_fork_are_not_hidden_by_valid_signatures() {
    let mut input = super::support::input();
    let mut highest = super::super::validation::validate_currentness(&input).unwrap().highest.unwrap();
    highest.subject.generation = 3;
    highest.checkpoint.revision = 4;
    input.retained = super::super::domain::RetainedWitnessState::Present(highest.clone());
    assert_eq!(
        super::super::validation::validate_currentness(&input),
        Err(super::super::domain::WitnessIssue::StaleCheckpoint)
    );
    // A rolled-back local store cannot suppress a fresh provider current-head read.
    input.retained = super::super::domain::RetainedWitnessState::Empty;
    super::support::observation(&mut input).current_head.subject.generation = 3;
    assert_eq!(
        super::super::validation::validate_currentness(&input),
        Err(super::super::domain::WitnessIssue::DomainSubstitution)
    );
    super::support::observation(&mut input).current_head.subject.generation = 2;
    highest.subject.generation = 2;
    highest.checkpoint.revision = 3;
    highest.checkpoint.checkpoint_id = super::support::reference("fork");
    input.retained = super::super::domain::RetainedWitnessState::Present(highest);
    assert_eq!(
        super::super::validation::validate_currentness(&input),
        Err(super::super::domain::WitnessIssue::Fork)
    );
}

// r[verify molten.world_witness.reconciliation]
#[test]
fn unavailable_fork_and_reserved_observations_keep_distinct_outcomes() {
    let mut input = super::support::input();
    super::support::observation(&mut input).current_head.phase = super::super::domain::CurrentHeadPhase::Reserved;
    assert!(super::super::validation::validate_currentness(&input).is_ok());
    assert_eq!(
        super::super::validation::validate_committed_currentness(&input),
        Err(super::super::domain::WitnessIssue::MissingCurrentness)
    );
    input.observation = Some(super::super::domain::WitnessObservation::Unavailable {
        append_may_have_occurred: true,
    });
    assert_eq!(
        super::super::validation::validate_currentness(&input),
        Err(super::super::domain::WitnessIssue::UncertainAppend)
    );
    input.observation = Some(super::super::domain::WitnessObservation::Unavailable {
        append_may_have_occurred: false,
    });
    assert_eq!(
        super::super::validation::validate_currentness(&input),
        Err(super::super::domain::WitnessIssue::Unavailable)
    );
    input.observation = Some(super::super::domain::WitnessObservation::Fork {
        provider_id: "reviewed-provider".into(),
        checkpoint_ids: Default::default(),
    });
    assert_eq!(
        super::super::validation::validate_currentness(&input),
        Err(super::super::domain::WitnessIssue::Fork)
    );
}
