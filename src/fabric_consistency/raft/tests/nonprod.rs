use super::*;

// r[verify molten.fabric_consistency.production_admission_consumers]
#[test]
pub(super) fn start_and_recovery_plans_carry_the_production_denial_receipt() {
    let decision = production_admission_decision().expect("production decision");
    assert!(!decision.is_admitted());
    let text = decision.diagnostics.join(";");
    assert!(text.contains("no environment-scoped production policy"), "{text}");
    assert_eq!(decision.policy_ref, None);
    assert_eq!(decision.source_binding_ref, None);

    let group = active_group();
    let plan = plan_live_replica_start(ReplicaStartInput {
        node_id: NODE_A.to_string(),
        membership: membership(&group),
        profile: profile(&group),
        port_bindings: port_bindings(),
        group,
    })
    .expect("live replica start plan");
    assert!(!plan.production_admitted);
    assert_eq!(plan.production_admission_ref, decision.receipt_ref);
    assert!(is_plan_production_denial(&plan).expect("planned denial"));

    let mut rebound = plan.clone();
    rebound.production_admitted = true;
    rebound.production_admission_ref = test_ref("substituted-production-decision");
    assert!(!is_plan_production_denial(&rebound).expect("rebound plan"));
    let recovered = plan_replica(rebound, &[], None, None).expect("recovery plan");
    assert!(!recovered.start_plan.production_admitted);
    assert_eq!(recovered.start_plan.production_admission_ref, decision.receipt_ref);
}

// r[verify molten.fabric_consistency.production_admission_consumers]
#[test]
pub(super) fn nonproduction_consumers_accept_only_the_bound_production_denial() {
    let denial = production_admission_decision().expect("production decision").receipt_ref;
    assert!(is_production_denial(ProductionClaim::Denied, &denial).expect("bound denial"));
    assert!(!is_production_denial(ProductionClaim::Admitted, &denial).expect("promoted claim"));
    let substituted = test_ref("substituted-production-decision");
    assert!(!is_production_denial(ProductionClaim::Denied, &substituted).expect("rebound claim"));
    assert!(!is_production_denial(ProductionClaim::Admitted, &substituted).expect("promoted rebound claim"));
}

// r[verify molten.fabric_consistency.production_admission_consumers]
#[test]
pub(super) fn a_pinned_admission_binds_start_and_recovered_plans_and_nothing_else() {
    let pinned = super::source::tests::fixtures::pinned();
    let group = active_group();
    let mut plan = plan_live_replica_start(ReplicaStartInput {
        node_id: NODE_A.to_string(),
        membership: membership(&group),
        profile: profile(&group),
        port_bindings: port_bindings(),
        group,
    })
    .expect("live replica start plan");
    assert!(is_plan_production_accepted(&plan, Some(&pinned)).expect("the bound denial stays accepted"));
    pinned.stamp(&mut plan).expect("stamped plan");
    assert!(plan.production_admitted);
    assert_eq!(plan.production_admission_ref, pinned.decision().receipt_ref);
    assert!(is_plan_production_accepted(&plan, Some(&pinned)).expect("pinned plan"));
    assert!(!is_plan_production_accepted(&plan, None).expect("unpinned consumer"));
    assert!(!is_plan_production_denial(&plan).expect("collaboration consumer"));

    let mut rebound = plan.clone();
    rebound.production_admission_ref = test_ref("substituted-production-decision");
    assert!(!is_plan_production_accepted(&rebound, Some(&pinned)).expect("rebound plan"));
    let recovered = plan_replica(plan, &[], None, None).expect("recovery plan").start_plan;
    assert!(!recovered.production_admitted, "recovery re-derives the denial until the start binds it again");
    assert!(is_plan_production_denial(&recovered).expect("recovered denial"));
}
