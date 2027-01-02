use super::*;

/// An active group whose engine is the five-voter live Raft profile.
pub(crate) fn five_voter_group() -> crate::fabric_consistency::Group {
    let manifest = test_ref("application-manifest");
    active_group_bound(
        GroupBindingSpec {
            extension_id: "extension-live-raft",
            manifest_ref: &manifest,
        },
        LIVE_RAFT_FIVE_VOTER_IMPLEMENTATION_PROFILE,
    )
}

pub(super) fn start_with(
    group: &crate::fabric_consistency::Group,
    voters: &[&str],
) -> crate::failures::Result<super::ReplicaStartPlan> {
    plan_live_replica_start(ReplicaStartInput {
        node_id: NODE_A.to_string(),
        membership: StaticMembership {
            voters: voters.iter().map(|voter| (*voter).to_string()).collect(),
            ..membership(group)
        },
        profile: profile(group),
        port_bindings: port_bindings(),
        group: group.clone(),
    })
}

// r[verify molten.consensus.live_raft_static_voter_counts]
// r[verify molten.fabric_consistency.production_admission_consumers]
#[test]
pub(super) fn five_voter_start_and_recovery_plans_carry_their_own_production_denial() {
    let group = five_voter_group();
    assert_eq!(implementation_voter_count(&group.engine_implementation_profile), Some(StaticVoterCount::Five));
    let plan = start_with(&group, &membership(&group).voters.iter().map(String::as_str).collect::<Vec<_>>())
        .expect("five-voter start plan");
    assert_eq!(plan.state.membership.voters, [NODE_A, NODE_B, NODE_C, NODE_D, NODE_E]);
    assert!(!plan.production_admitted);
    let five = production_admission_decision_for(StaticVoterCount::Five).expect("five-voter decision");
    let three = production_admission_decision().expect("three-voter decision");
    assert!(!five.is_admitted());
    assert!(five.diagnostics.join(";").contains("live-raft-static-5-v1"));
    assert_eq!(plan.production_admission_ref, five.receipt_ref);
    assert_ne!(five.receipt_ref, three.receipt_ref);
    assert!(is_plan_production_denial(&plan).expect("five-voter planned denial"));

    let mut rebound = plan.clone();
    rebound.production_admission_ref = three.receipt_ref.clone();
    assert!(!is_plan_production_denial(&rebound).expect("a five-voter plan bound to the three-voter denial"));
    let recovered = plan_replica(rebound, &[], None, None).expect("five-voter recovery plan");
    assert!(!recovered.start_plan.production_admitted);
    assert_eq!(recovered.start_plan.production_admission_ref, five.receipt_ref);

    let three_plan = start_with(&active_group(), &[NODE_C, NODE_A, NODE_B]).expect("three-voter start plan");
    assert_eq!(three_plan.production_admission_ref, three.receipt_ref);
    assert_eq!(
        production_admission_decision_for(StaticVoterCount::Three).expect("three").receipt_ref,
        three.receipt_ref
    );
}

// r[verify molten.consensus.live_raft_static_voter_counts]
#[test]
pub(super) fn start_admission_denies_four_six_and_mixed_voter_counts() {
    let three = active_group();
    let five = five_voter_group();
    let four_voters = [NODE_A, NODE_B, NODE_C, NODE_D];
    let six_voters = [NODE_A, NODE_B, NODE_C, NODE_D, NODE_E, "node-f"];
    let five_voters = [NODE_A, NODE_B, NODE_C, NODE_D, NODE_E];
    let cases: [(&crate::fabric_consistency::Group, &[&str], usize); 6] = [
        (&three, &four_voters, 3),
        (&three, &six_voters, 3),
        (&three, &five_voters, 3),
        (&five, &four_voters, 5),
        (&five, &six_voters, 5),
        (&five, &[NODE_A, NODE_B, NODE_C], 5),
    ];
    for (group, voters, required) in cases {
        let error = start_with(group, voters).expect_err("an unadmitted voter count must deny");
        let text = error.to_string();
        assert!(text.contains(&format!("requires exactly {required} voters")), "{} voters: {text}", voters.len());
    }
    let manifest = test_ref("application-manifest");
    let unknown = active_group_bound(
        GroupBindingSpec {
            extension_id: "extension-live-raft",
            manifest_ref: &manifest,
        },
        "live-raft-static-4-v1",
    );
    let error = start_with(&unknown, &four_voters).expect_err("an unregistered voter profile must deny");
    assert!(error.to_string().contains("exact admitted algorithm and implementation profile"));
}

// r[verify molten.consensus.live_raft_static_voter_counts]
#[test]
pub(super) fn a_three_voter_peer_message_never_reaches_a_five_voter_replica() {
    let three = active_group();
    let five = five_voter_group();
    assert_ne!(three.binding_ref, five.binding_ref);
    let candidate = started_state(&three, NODE_A);
    let election = apply_replica_event(&candidate, ReplicaEvent::ElectionTimeout {
        timer_ref: candidate.active_election_timer_ref.clone(),
    })
    .expect("three-voter campaign");
    let error = apply_replica_event(&started_state(&five, NODE_B), ReplicaEvent::Message {
        envelope: sent_envelope_to(&election, NODE_B),
    })
    .expect_err("a vote request from the three-voter group must deny");
    assert!(error.to_string().contains("substituted group binding"));
}

// r[verify molten.consensus.live_raft_static_voter_counts]
// r[verify molten.fabric_consistency.production_admission_consumers]
#[test]
pub(super) fn a_pinned_three_voter_admission_never_binds_a_five_voter_plan() {
    let pinned = super::source::tests::fixtures::pinned();
    let group = five_voter_group();
    let mut plan = start_with(&group, &membership(&group).voters.iter().map(String::as_str).collect::<Vec<_>>())
        .expect("five-voter start plan");
    assert!(is_plan_production_accepted(&plan, Some(&pinned)).expect("the five-voter denial stays accepted"));
    let error = pinned.stamp(&mut plan).expect_err("a five-voter plan must refuse the pin");
    assert!(error.to_string().contains("binds only a three-voter plan"), "{error}");
    assert!(!plan.production_admitted);

    let mut promoted = plan.clone();
    promoted.production_admitted = true;
    promoted.production_admission_ref = pinned.decision().receipt_ref.clone();
    assert!(!is_plan_production_accepted(&promoted, Some(&pinned)).expect("a five-voter plan bound to the pin"));
    assert!(!is_plan_production_accepted(&promoted, None).expect("an unpinned five-voter consumer"));

    let mut three = start_with(&active_group(), &[NODE_C, NODE_A, NODE_B]).expect("three-voter start plan");
    pinned.stamp(&mut three).expect("a three-voter plan takes the pin");
    assert!(is_plan_production_accepted(&three, Some(&pinned)).expect("pinned three-voter plan"));
}
