// r[verify molten.world_witness.finalization]
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[test]
fn stage_precedes_request_and_exact_witnessed_finalization_is_admitted() {
    let input = super::support::finalization();
    let stage = super::super::planning::StageInput {
        staged: input.staged.clone(),
        authenticated: true,
        authority: input.authority.clone(),
    };
    let request = super::super::planning::plan_stage(&stage).unwrap();
    assert_eq!(request.subject, input.currentness.subject);
    assert_eq!(request.operation_id, input.staged.operation_id);
    let plan = super::super::planning::plan_finalization(&input).unwrap();
    assert_eq!(plan.transition.after, input.staged.transition.after);
    assert_eq!(plan.currentness.highest.unwrap().subject, input.currentness.subject);
}

// r[verify molten.world_witness.provider_boundary]
#[test]
fn witnessed_claim_never_overrides_denied_or_stale_authority() {
    let mut input = super::support::finalization();
    input.authority.admitted = false;
    assert_eq!(
        super::super::planning::plan_finalization(&input),
        Err(super::super::domain::WitnessIssue::AuthorityDenied)
    );
    input.authority.admitted = true;
    input.authority.observed_generation = 0;
    assert_eq!(
        super::super::planning::plan_finalization(&input),
        Err(super::super::domain::WitnessIssue::AuthorityDenied)
    );
    input.authority.observed_generation = 1;
    input.authority.policy_ref =
        crate::world_head::WorldHeadPolicyRef::new(super::support::reference("other")).unwrap();
    assert_eq!(
        super::super::planning::plan_finalization(&input),
        Err(super::super::domain::WitnessIssue::AuthorityDenied)
    );
}

// r[verify molten.world_witness.finalization]
#[test]
fn witnessed_orphan_cannot_move_head_after_local_contention_or_stage_replacement() {
    let mut input = super::support::finalization();
    input.current_head = Some(input.staged.transition.after.clone());
    assert_eq!(
        super::super::planning::plan_finalization(&input),
        Err(super::super::domain::WitnessIssue::LocalConflict)
    );
    input.current_head = input.staged.transition.before.clone();
    input.durable_stage = None;
    assert_eq!(
        super::super::planning::plan_finalization(&input),
        Err(super::super::domain::WitnessIssue::InvalidStage)
    );
    input.durable_stage = Some(input.staged.clone());
    input.currentness.operation_id = super::support::reference("substituted");
    assert_eq!(
        super::super::planning::plan_finalization(&input),
        Err(super::super::domain::WitnessIssue::InvalidStage)
    );
}

// r[verify molten.world_witness.profiles]
#[test]
fn local_only_evidence_cannot_publish_strong_policy_head() {
    let mut input = super::support::finalization();
    input.currentness.observation = None;
    assert_eq!(
        super::super::planning::plan_finalization(&input),
        Err(super::super::domain::WitnessIssue::MissingCurrentness)
    );
    input.currentness.selected_profile = super::super::domain::AssuranceProfile::LocalGenerationV1;
    input.staged.selected_profile = super::super::domain::AssuranceProfile::LocalGenerationV1;
    input.durable_stage = Some(input.staged.clone());
    assert_eq!(
        super::super::planning::plan_finalization(&input),
        Err(super::super::domain::WitnessIssue::ProfileDowngrade)
    );
}

// r[verify molten.world_witness.finalization]
#[test]
fn unauthenticated_and_non_successor_claims_cannot_be_staged() {
    let input = super::support::finalization();
    let mut stage = super::super::planning::StageInput {
        staged: input.staged,
        authenticated: false,
        authority: input.authority,
    };
    assert_eq!(super::super::planning::plan_stage(&stage), Err(super::super::domain::WitnessIssue::InvalidStage));
    stage.authenticated = true;
    stage.staged.transition.after.generation = 4;
    assert_eq!(super::super::planning::plan_stage(&stage), Err(super::super::domain::WitnessIssue::InvalidStage));
}
