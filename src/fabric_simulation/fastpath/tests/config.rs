//! World input validation, positive and negative.

#[test]
fn scripted_and_seeded_inputs_are_admitted_for_three_and_five_voters() {
    for voters in molten_raft_core::model::StaticVoterCount::ALL {
        for input in [
            super::super::FastPathWorldInput::scripted(
                voters,
                crate::fabric_simulation::fastpath::MAX_WORLD_OPERATIONS,
            ),
            super::super::FastPathWorldInput::seeded(voters, 3),
        ] {
            assert!(crate::fabric_simulation::fastpath::validate_world_input(&input).is_empty(), "{input:?}");
            let world = crate::fabric_simulation::fastpath::FastPathWorld::new(input).expect("admitted world");
            let expected = usize::try_from(voters.voters()).expect("voter count");
            assert_eq!(world.committed_projections().len(), expected);
        }
    }
}

#[test]
fn every_out_of_bound_input_field_is_refused() {
    let base = super::super::FastPathWorldInput::seeded(molten_raft_core::model::StaticVoterCount::Three, 0);
    let cases = [
        (
            super::super::FastPathWorldInput {
                operations: 0,
                ..base.clone()
            },
            crate::fabric_simulation::fastpath::WorldInputIssue::NoOperations,
        ),
        (
            super::super::FastPathWorldInput {
                operations: crate::fabric_simulation::fastpath::MAX_WORLD_OPERATIONS + 1,
                ..base.clone()
            },
            crate::fabric_simulation::fastpath::WorldInputIssue::TooManyOperations,
        ),
        (
            super::super::FastPathWorldInput {
                max_choices: 0,
                ..base.clone()
            },
            crate::fabric_simulation::fastpath::WorldInputIssue::NoChoices,
        ),
        (
            super::super::FastPathWorldInput {
                max_choices: crate::fabric_simulation::fastpath::MAX_WORLD_CHOICES + 1,
                ..base.clone()
            },
            crate::fabric_simulation::fastpath::WorldInputIssue::TooManyChoices,
        ),
        (
            super::super::FastPathWorldInput {
                inflight_bound: 0,
                ..base.clone()
            },
            crate::fabric_simulation::fastpath::WorldInputIssue::ZeroInflightBound,
        ),
        (
            super::super::FastPathWorldInput {
                fault_stride: 0,
                ..base.clone()
            },
            crate::fabric_simulation::fastpath::WorldInputIssue::ZeroFaultStride,
        ),
    ];
    for (input, issue) in cases {
        assert_eq!(crate::fabric_simulation::fastpath::validate_world_input(&input), vec![issue]);
        assert!(crate::fabric_simulation::fastpath::FastPathWorld::new(input).is_err());
    }
}

#[test]
fn an_over_budget_fault_class_is_refused_by_name() {
    let mut input = super::super::FastPathWorldInput::seeded(molten_raft_core::model::StaticVoterCount::Five, 0);
    input.budget.crashes = crate::fabric_simulation::fastpath::MAX_FAULT_ACTIVATIONS + 1;
    assert_eq!(crate::fabric_simulation::fastpath::validate_world_input(&input), vec![
        crate::fabric_simulation::fastpath::WorldInputIssue::FaultBudgetExceeded("crashes")
    ]);
    input.budget.crashes = crate::fabric_simulation::fastpath::MAX_FAULT_ACTIVATIONS;
    assert!(crate::fabric_simulation::fastpath::validate_world_input(&input).is_empty());
}
