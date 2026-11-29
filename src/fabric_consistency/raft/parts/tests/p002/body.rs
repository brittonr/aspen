
// r[verify molten.fabric_consistency.production_admission_consumers]
#[test]
fn start_and_recovery_plans_carry_the_production_denial_receipt() {
    let decision = production_admission_decision().expect("production decision");
    assert!(!decision.is_admitted());
    let text = decision.diagnostics.join(";");
    assert!(text.contains("no environment-scoped production policy"), "{text}");
    assert!(text.contains("no operator approval receipt"), "{text}");
    assert_eq!(decision.policy_ref, None);
    assert_eq!(decision.approval_ref, None);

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
fn nonproduction_consumers_accept_only_the_bound_production_denial() {
    let denial = production_admission_decision().expect("production decision").receipt_ref;
    assert!(is_production_denial(false, &denial).expect("bound denial"));
    assert!(!is_production_denial(true, &denial).expect("promoted claim"));
    let substituted = test_ref("substituted-production-decision");
    assert!(!is_production_denial(false, &substituted).expect("rebound claim"));
    assert!(!is_production_denial(true, &substituted).expect("promoted rebound claim"));
}
