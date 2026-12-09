// r[verify molten.world_witness.currentness]
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[test]
fn admitted_quorum_can_grow_but_retained_witness_strength_cannot_shrink() {
    let mut input = super::support::input();
    input.policy.allowed_witnesses.insert("independent-b".into());
    input.policy.minimum_quorum = 2;
    super::support::observation(&mut input).quorum.witnesses.insert("independent-b".into());
    let highest = super::super::validation::validate_currentness(&input).unwrap().highest.unwrap();
    input.retained = super::super::domain::RetainedWitnessState::Present(highest.clone());
    super::support::observation(&mut input).consistency.predecessor = Some(highest.checkpoint.checkpoint_id);
    input.policy.minimum_quorum = 1;
    super::support::observation(&mut input).quorum.witnesses.remove("independent-b");
    assert_eq!(
        super::super::validation::validate_currentness(&input),
        Err(super::super::domain::WitnessIssue::InsufficientQuorum)
    );
}

// r[verify molten.world_witness.verification]
#[test]
fn advance_must_extend_exact_highest_checkpoint_and_cannot_substitute_same_generation() {
    let mut input = super::support::input();
    let highest = super::super::validation::validate_currentness(&input).unwrap().highest.unwrap();
    input.retained = super::super::domain::RetainedWitnessState::Present(highest.clone());
    super::support::observation(&mut input).checkpoint.revision += 1;
    super::support::observation(&mut input).checkpoint.checkpoint_id = super::support::reference("next-checkpoint");
    let next_checkpoint = super::support::reference("next-checkpoint");
    super::support::observation(&mut input).inclusion.checkpoint_id = next_checkpoint.clone();
    super::support::observation(&mut input).consistency.checkpoint_id = next_checkpoint.clone();
    super::support::observation(&mut input).quorum.checkpoint_id = next_checkpoint.clone();
    super::support::observation(&mut input).current_head.checkpoint_id = next_checkpoint;
    assert_eq!(
        super::super::validation::validate_currentness(&input),
        Err(super::super::domain::WitnessIssue::FailedConsistency)
    );
    super::support::observation(&mut input).consistency.predecessor = Some(highest.checkpoint.checkpoint_id);
    input.subject.claim_ref =
        crate::world_head::WorldHeadClaimRef::new(super::support::reference("conflicting")).unwrap();
    let subject = input.subject.clone();
    super::support::observation(&mut input).append.subject = subject.clone();
    super::support::observation(&mut input).inclusion.subject = subject.clone();
    super::support::observation(&mut input).current_head.subject = subject;
    assert_eq!(
        super::super::validation::validate_currentness(&input),
        Err(super::super::domain::WitnessIssue::Fork)
    );
    input.subject.generation += 1;
    let subject = input.subject.clone();
    super::support::observation(&mut input).append.subject = subject.clone();
    super::support::observation(&mut input).inclusion.subject = subject.clone();
    super::support::observation(&mut input).current_head.subject = subject;
    assert_eq!(
        super::super::validation::validate_currentness(&input).unwrap().highest.unwrap().subject,
        input.subject
    );
}
