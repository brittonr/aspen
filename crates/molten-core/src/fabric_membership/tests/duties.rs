use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.modularity.fabric_boundary.core.plan]
// r[verify molten.modularity.fabric_boundary.validation]
// r[verify molten.fabric_membership.recruitment]
// r[verify molten.fabric_membership.fencing]
#[test]
fn recruitment_requires_ack_and_rejects_delayed_or_stale_fenced_work() {
    let active = active_assignment();
    assert_eq!(active.state, AssignmentState::Active);

    let draining =
        apply_assignment_command(&active, &command(&active, AssignmentCommandKind::BeginDrain, "begin-drain"))
            .expect("begin drain")
            .next;
    let released = apply_assignment_command(&draining, &command(&draining, AssignmentCommandKind::Release, "release"))
        .expect("release")
        .next;
    let delayed = apply_assignment_command(
        &released,
        &command(&released, AssignmentCommandKind::Acknowledge, "delayed-acknowledge"),
    )
    .expect_err("delayed acknowledgement denied");
    assert!(delayed.contains(&AssignmentIssue::InvalidTransition {
        state: AssignmentState::Released,
        command: AssignmentCommandKind::Acknowledge,
    }));

    let profile = FencingProfile {
        schema: FENCING_PROFILE_SCHEMA.to_string(),
        profile_id: "process-fence-v1".to_string(),
        profile_ref: test_ref("fencing-profile"),
        authority_ref: test_ref("assignment-authority"),
        effect_port_ref: test_ref("fenced-effect-port"),
        enforcement: FencingEnforcement::ProcessLocal,
    };
    let operation = FencedOperation {
        assignment_id: active.assignment_id.clone(),
        service_generation: active.service_generation,
        assignment_epoch: active.assignment_epoch,
        fencing_token: active.fencing_token,
        fencing_profile_ref: active.fencing_profile_ref.clone(),
        authority_ref: active.authority_ref.clone(),
        required_enforcement: FencingEnforcement::QuorumOrdered,
    };
    let weak = validate_fenced_operation(&active, &profile, &operation, EnforcedFence {
        assignment_epoch: active.assignment_epoch,
        fencing_token: active.fencing_token,
    })
    .expect_err("weak fencing overclaim denied");
    assert!(weak.contains(&AssignmentIssue::FencingStrengthInsufficient {
        available: FencingEnforcement::ProcessLocal,
        required: FencingEnforcement::QuorumOrdered,
    }));

    let stale = validate_fenced_operation(&active, &profile, &operation, EnforcedFence {
        assignment_epoch: SUCCESSOR_EPOCH,
        fencing_token: SUCCESSOR_TOKEN,
    })
    .expect_err("stale assignment denied");
    assert!(stale.iter().any(|issue| matches!(issue, AssignmentIssue::StaleAssignmentEpoch { .. })));
    assert!(stale.iter().any(|issue| matches!(issue, AssignmentIssue::StaleFencingToken { .. })));

    let successor = propose_assignment(&proposal(true)).expect("successor advances epoch");
    assert_eq!(successor.predecessor_epoch, Some(ASSIGNMENT_EPOCH));
}

// r[verify molten.fabric_membership.drain_replace]
#[test]
fn planned_drain_and_failed_replacement_keep_uncertainty_explicit() {
    let active = active_assignment();
    let draining =
        apply_assignment_command(&active, &command(&active, AssignmentCommandKind::BeginDrain, "planned-drain"))
            .expect("drain")
            .next;
    let waiting = DrainProgress {
        assignment_id: draining.assignment_id.clone(),
        assignment_epoch: draining.assignment_epoch,
        new_work_stopped: true,
        handoff_required: true,
        handoff_complete: false,
        checkpoint_ref: None,
        role_stopped: false,
        release_acknowledged: false,
        grace_deadline_ticks: GRACE_DEADLINE,
        now_ticks: NOW,
    };
    assert_eq!(evaluate_drain(&draining, &waiting).expect("wait"), DrainDecision::Continue);
    let timed_out = DrainProgress {
        now_ticks: AFTER_GRACE,
        ..waiting
    };
    assert_eq!(
        evaluate_drain(&draining, &timed_out).expect("bounded timeout"),
        DrainDecision::ForceReleaseUncertain
    );

    let released_assignment =
        apply_assignment_command(&draining, &command(&draining, AssignmentCommandKind::Release, "drain-release"))
            .expect("release after drain")
            .next;
    let reservation = CapacityReservation {
        reservation_ref: released_assignment.resource_reservation_ref.clone(),
        node_id: released_assignment.node_id.clone(),
        resources: ResourceAmount {
            cpu_millis: CPU_REQUEST,
            memory_bytes: MEMORY_REQUEST,
            storage_bytes: STORAGE_REQUEST,
        },
        assignment_epoch: released_assignment.assignment_epoch,
        released: false,
    };
    let released_reservation = release_capacity_reservation(&reservation, &released_assignment)
        .expect("released assignment frees reservation");
    assert!(released_reservation.released);
    let mut wrong_reservation = reservation;
    wrong_reservation.node_id = "node-b".to_string();
    assert_eq!(
        release_capacity_reservation(&wrong_reservation, &released_assignment),
        Err(AssignmentIssue::ResourceReservationMismatch)
    );

    let mut replace = command(&draining, AssignmentCommandKind::BeginReplacement, "failure-replacement");
    replace.uncertain_old_owner = true;
    let replacing = apply_assignment_command(&draining, &replace).expect("replace uncertain owner").next;
    assert_eq!(replacing.state, AssignmentState::Replacing);
    assert!(replacing.uncertain_old_owner);
}

// r[verify molten.fabric_membership.live_sim_parity]
#[test]
fn provider_parity_detects_drift_without_cross_profile_state_leakage() {
    let live = admitted();
    let mut simulation = live.clone();
    simulation.profile.provider_kind = MembershipProviderKind::DeterministicSimulation;
    simulation.profile.profile_ref = test_ref("simulation-profile");
    simulation.profile.authority_strength = MembershipAuthorityStrength::ObservationOnly;
    simulation.view.source_profile_ref = simulation.profile.profile_ref.clone();
    simulation.view.source_evidence_ref = test_ref("simulation-source-evidence");
    simulation.view.authority_ref = test_ref("simulation-authority");
    let observations = alloc::collections::BTreeMap::new();
    let reservations = Vec::new();
    validate_provider_parity(
        &ProviderProjection {
            view: &live,
            observations: &observations,
            reservations: &reservations,
        },
        &ProviderProjection {
            view: &simulation,
            observations: &observations,
            reservations: &reservations,
        },
    )
    .expect("provider-specific authority can preserve one semantic contract");
    assert_ne!(live.profile.profile_ref, simulation.profile.profile_ref);

    simulation.view.epoch = SUCCESSOR_EPOCH;
    let issues = validate_provider_parity(
        &ProviderProjection {
            view: &live,
            observations: &observations,
            reservations: &reservations,
        },
        &ProviderProjection {
            view: &simulation,
            observations: &observations,
            reservations: &reservations,
        },
    )
    .expect_err("view drift detected");
    assert!(issues.contains(&MembershipIssue::ProviderParityMismatch("membership-view")));
}

// r[verify molten.fabric_membership.healthy_first_placement_and_time_basis_reduction]
#[test]
fn failure_reduction_never_compares_ticks_across_time_bases() {
    let admitted = admitted();
    let profiles = vec![
        triage::detector(triage::DetectorSpec {
            profile_label: "detector-basis-a",
            basis_label: "basis-a",
        }),
        triage::detector(triage::DetectorSpec {
            profile_label: "detector-basis-b",
            basis_label: "basis-b",
        }),
    ];
    // Raw ticks would say node-a recovered (95 > 80), but the ticks belong to unrelated bases.
    let observations = vec![
        triage::timed_observation(triage::TimedObsSpec {
            node_id: "node-a",
            class: FailureObservationClass::Unavailable,
            detector_label: "detector-basis-a",
            observed_at_ticks: OBSERVED_AT - 10,
        }),
        triage::timed_observation(triage::TimedObsSpec {
            node_id: "node-a",
            class: FailureObservationClass::Reachable,
            detector_label: "detector-basis-b",
            observed_at_ticks: OBSERVED_AT + 5,
        }),
    ];
    for input in [
        observations.clone(),
        observations.iter().rev().cloned().collect::<Vec<_>>(),
    ] {
        let reduced = reduce_failure_observations(&admitted, &profiles, &input, NOW).expect("reduction");
        assert_eq!(reduced["node-a"].class, FailureObservationClass::Unavailable);
        assert_eq!(reduced["node-a"].detector_profile_ref, test_ref("detector-basis-a"));
    }

    // Within one shared basis the later Reachable observation does supersede the earlier one.
    let shared = vec![
        triage::detector(triage::DetectorSpec {
            profile_label: "detector-basis-a",
            basis_label: "basis-a",
        }),
        triage::detector(triage::DetectorSpec {
            profile_label: "detector-basis-b",
            basis_label: "basis-a",
        }),
    ];
    let reduced = reduce_failure_observations(&admitted, &shared, &observations, NOW).expect("shared basis");
    assert_eq!(reduced["node-a"].class, FailureObservationClass::Reachable);
}
