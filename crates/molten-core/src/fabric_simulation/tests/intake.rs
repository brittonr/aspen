use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[test]
fn complete_world_admits_and_normalizes_every_required_port() {
    let mut world = valid_world();
    world.nodes.reverse();
    world.port_profiles.reverse();

    let admitted = admit_simulated_world(&world).expect("complete deterministic world");

    assert_eq!(admitted.manifest.nodes.len(), EXPECTED_NODE_COUNT);
    assert_eq!(admitted.manifest.port_profiles.len(), EXPECTED_PORT_COUNT);
    assert_eq!(admitted.manifest.workload.len(), EXPECTED_WORKLOAD_COUNT);
    assert_eq!(admitted.manifest.nodes[0].node_id, "node-a");
    assert_eq!(admitted.manifest.port_profiles[0].class, crate::fabric::FabricPortClass::Authority);
    assert!(admitted.manifest.port_profiles.iter().all(|profile| profile.deterministic));
    assert!(admitted.manifest.ambient_inputs.is_empty());
}

#[test]
fn world_denies_ambient_input_missing_port_direct_mutation_and_claim_overreach() {
    let mut world = valid_world();
    world.ambient_inputs.push("std.env.HOME".to_string());
    world.port_profiles.retain(|profile| profile.class != crate::fabric::FabricPortClass::Consistency);
    world.faults[0].direct_extension_state_mutation = true;
    world.claim_profile = SimulationClaimProfile::MultiProcessLive;

    let issues = admit_simulated_world(&world).expect_err("unsafe world must deny");

    assert!(issues.contains(&WorldIssue::AmbientInput("std.env.HOME".to_string())));
    assert!(issues.contains(&WorldIssue::MissingPortClass(crate::fabric::FabricPortClass::Consistency)));
    assert!(issues.contains(&WorldIssue::DirectExtensionStateMutation("delay-node-a".to_string())));
    assert!(issues.contains(&WorldIssue::ClaimOverreach(SimulationClaimProfile::MultiProcessLive)));
}

#[test]
fn every_named_fault_admits_only_through_a_declared_port_boundary() {
    let mut world = valid_world();
    let faults = [
        SimulationFaultKind::Delay,
        SimulationFaultKind::Drop,
        SimulationFaultKind::Duplicate,
        SimulationFaultKind::Reorder,
        SimulationFaultKind::Partition,
        SimulationFaultKind::Reset,
        SimulationFaultKind::BoundedCorruption,
        SimulationFaultKind::CapacityExhaustion,
        SimulationFaultKind::Pause,
        SimulationFaultKind::Crash,
        SimulationFaultKind::Restart,
        SimulationFaultKind::ClockSkew,
        SimulationFaultKind::ClockJump,
        SimulationFaultKind::AuthorityRevocation,
        SimulationFaultKind::MembershipChange,
        SimulationFaultKind::PlacementReplacement,
        SimulationFaultKind::ConsistencyQuorumLoss,
    ];
    assert_eq!(faults.len(), EXPECTED_FAULT_KIND_COUNT);
    for profile in &mut world.port_profiles {
        profile.declared_faults = faults.to_vec();
    }
    world.faults = faults
        .into_iter()
        .enumerate()
        .map(|(index, kind)| {
            let boundary = fault_boundary(kind);
            let target = world
                .port_profiles
                .iter()
                .find(|profile| profile.class == boundary)
                .expect("fault boundary profile")
                .port_id
                .clone();
            SimulationFaultAction {
                fault_id: format!("fault-{}", kind.as_str()),
                kind,
                target,
                boundary,
                activate_at_choice: u64::try_from(index).expect("fault index"),
                duration_choices: Some(1),
                resource_cost: UNIT_RESOURCE_COST,
                expected_observation: format!("{}-observed", kind.as_str()),
                direct_extension_state_mutation: false,
            }
        })
        .collect();

    let admitted = admit_simulated_world(&world).expect("all named faults at declared boundaries");

    assert_eq!(admitted.manifest.faults.len(), EXPECTED_FAULT_KIND_COUNT);
    assert!(admitted.manifest.faults.iter().all(|fault| {
        admitted
            .manifest
            .port_profiles
            .iter()
            .any(|profile| profile.class == fault.boundary && profile.declared_faults.contains(&fault.kind))
    }));
}

#[test]
fn world_denies_same_engine_drift_duplicate_node_unbounded_run_and_stale_generation() {
    let mut world = valid_world();
    world.nodes[0].same_core.live.protocol_core_ref = content_ref('0');
    world.nodes.push(world.nodes[0].clone());
    world.nodes[0].generation = 0;
    world.bounds.max_events = 0;

    let issues = admit_simulated_world(&world).expect_err("identity and bound failures must deny");

    assert!(issues.contains(&WorldIssue::SameCoreMismatch {
        node_id: "node-a".to_string(),
        field: "protocol-core-ref",
    }));
    assert!(issues.contains(&WorldIssue::DuplicateNode("node-a".to_string())));
    assert!(issues.contains(&WorldIssue::ZeroGeneration("node-a".to_string())));
    assert!(issues.contains(&WorldIssue::Unbounded("max-events")));
}

#[test]
fn scheduler_repeats_canonical_choice_and_replay_rejects_ineligible_choice() {
    let world = admit_simulated_world(&valid_world()).expect("world");
    let state = SimulationSchedulerState::default();
    let eligible = vec![
        EligibleChoice {
            kind: SchedulerChoiceKind::TimerFire,
            choice_id: "timer-b".to_string(),
            node_id: "node-b".to_string(),
            generation: TEST_GENERATION,
            ready_at_tick: SECOND_READY_TICK,
        },
        EligibleChoice {
            kind: SchedulerChoiceKind::Runnable,
            choice_id: "run-a".to_string(),
            node_id: "node-a".to_string(),
            generation: TEST_GENERATION,
            ready_at_tick: FIRST_READY_TICK,
        },
    ];

    let first = select_simulation_choice(&world, &state, &eligible, None).expect("first choice");
    let replay = select_simulation_choice(&world, &state, &eligible, Some(&first.record.selected.choice_id))
        .expect("recorded replay choice");
    let divergence = select_simulation_choice(&world, &state, &eligible, Some("missing-choice"))
        .expect_err("ineligible replay choice must stop");

    assert_eq!(first.record, replay.record);
    assert_eq!(first.record.selected.choice_id, "run-a");
    assert_eq!(first.next.virtual_tick, FIRST_READY_TICK);
    assert!(matches!(
        divergence,
        SimulationSchedulerIssue::RecordedChoiceNotEligible(ReplayDivergence { position: 0, .. })
    ));
}

#[test]
fn scheduler_denies_stale_generation_and_explicit_bounds() {
    let mut manifest = valid_world();
    manifest.bounds.max_choices = 1;
    let world = admit_simulated_world(&manifest).expect("bounded world");
    let eligible = [EligibleChoice {
        kind: SchedulerChoiceKind::Runnable,
        choice_id: "run-a".to_string(),
        node_id: "node-a".to_string(),
        generation: NEXT_GENERATION,
        ready_at_tick: FIRST_READY_TICK,
    }];

    let stale = select_simulation_choice(&world, &SimulationSchedulerState::default(), &eligible, None)
        .expect_err("stale generation must deny");

    assert!(matches!(
        stale,
        SimulationSchedulerIssue::StaleGeneration {
            node_id,
            expected: TEST_GENERATION,
            actual: NEXT_GENERATION,
        } if node_id == "node-a"
    ));
}

#[test]
fn seeded_selection_exploration_is_deterministic_and_seed_divergent() {
    let first_seed = seeded_selection_index(SeededSelectionInput {
        seed: EXPLORATION_SEED_A,
        position: 0,
        eligible_count: 4,
    });
    let repeated = seeded_selection_index(SeededSelectionInput {
        seed: EXPLORATION_SEED_A,
        position: 0,
        eligible_count: 4,
    });
    let other_seed = seeded_selection_index(SeededSelectionInput {
        seed: EXPLORATION_SEED_B,
        position: 0,
        eligible_count: 4,
    });

    assert_eq!(first_seed, repeated);
    assert!(first_seed < 4);
    assert_ne!(first_seed, other_seed);
    assert_eq!(
        seeded_selection_index(SeededSelectionInput {
            seed: EXPLORATION_SEED_A,
            position: 0,
            eligible_count: 1,
        }),
        0
    );
}

#[test]
fn time_advance_denies_backwards_and_out_of_bounds_ticks() {
    let world = admit_simulated_world(&valid_world()).expect("world");
    let state = SimulationSchedulerState {
        virtual_tick: SECOND_READY_TICK,
        ..SimulationSchedulerState::default()
    };

    let backwards = advance_simulation_time(&world, &state, FIRST_READY_TICK).expect_err("backwards time must deny");
    let beyond = advance_simulation_time(&world, &state, TEST_MAX_TICKS + 1).expect_err("tick bound must deny");
    let forward = advance_simulation_time(&world, &state, TEST_MAX_TICKS).expect("forward time advances");

    assert!(matches!(backwards, SimulationSchedulerIssue::TimeWentBackwards {
        current: SECOND_READY_TICK,
        requested: FIRST_READY_TICK,
    }));
    assert!(matches!(
        beyond,
        SimulationSchedulerIssue::VirtualTimeBoundExceeded {
            next,
            maximum: TEST_MAX_TICKS,
        } if next == TEST_MAX_TICKS + 1
    ));
    assert_eq!(forward.virtual_tick, TEST_MAX_TICKS);
}
