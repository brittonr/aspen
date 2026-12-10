mod causal;
#[path = "tests/differential.rs"]
mod compare;
#[path = "tests/protocol.rs"]
mod wire;

use super::*;

const EXPECTED_REFERENCE_SERVICES: usize = 3;
const EXPECTED_WORKLOAD_STEPS: usize = 6;
const EXPECTED_PORT_EVENTS_PER_STEP: usize = REQUIRED_SIMULATION_PORT_CLASS_COUNT;
const EXPECTED_ADAPTER_EVENTS: usize = EXPECTED_WORKLOAD_STEPS * 2;
const EXPECTED_CHOICE_RECORDS: usize = EXPECTED_WORKLOAD_STEPS + EXPECTED_ADAPTER_EVENTS;
const EXPECTED_PORT_EVENTS: usize = EXPECTED_WORKLOAD_STEPS * EXPECTED_PORT_EVENTS_PER_STEP + EXPECTED_ADAPTER_EVENTS;
const EXPECTED_CAUSAL_WORKLOAD_STEPS: usize = 1;

// r[verify molten.fabric_simulation.world_manifest]
// r[verify molten.fabric_simulation.same_core]
// r[verify molten.fabric_simulation.port_substitution]
#[test]
fn reference_world_binds_same_core_and_every_deterministic_port_class() {
    let world = build_reference_simulated_world().expect("reference world");

    assert!(world.world_ref.starts_with("blake3:"));
    assert_eq!(world.admitted.manifest.nodes.len(), EXPECTED_REFERENCE_SERVICES);
    assert_eq!(world.admitted.manifest.port_profiles.len(), REQUIRED_SIMULATION_PORT_CLASS_COUNT);
    assert!(world.admitted.manifest.ambient_inputs.is_empty());
    assert!(world.admitted.manifest.port_profiles.iter().all(|profile| profile.deterministic));
    for node in &world.admitted.manifest.nodes {
        assert_eq!(node.same_core.simulation, node.same_core.live);
        assert!(
            node.required_port_classes
                .iter()
                .all(|class| { world.admitted.manifest.port_profiles.iter().any(|profile| profile.class == *class) })
        );
    }
    for class in REQUIRED_SIMULATION_PORT_CLASSES {
        assert!(world.admitted.manifest.port_profiles.iter().any(|profile| profile.class == class));
    }
}

// r[verify molten.fabric_simulation.scheduler]
// r[verify molten.fabric_simulation.fault_model]
// r[verify molten.fabric_simulation.invariants]
// r[verify molten.fabric_simulation.reference_services]
// r[verify molten.fabric_simulation.fabric_sufficiency]
// r[verify molten.fabric_simulation.evidence]
#[test]
fn three_reference_services_run_through_host_callbacks_and_named_ports() {
    let fixture = run_reference_fixture().expect("reference simulation");

    assert_eq!(fixture.run.summary.decision, SimulationDecision::Pass);
    assert_eq!(fixture.run.summary.choice_records.len(), EXPECTED_CHOICE_RECORDS);
    assert_eq!(fixture.observations.len(), EXPECTED_WORKLOAD_STEPS);
    assert_eq!(fixture.port_events.len(), EXPECTED_PORT_EVENTS);
    assert_eq!(fixture.run.summary.final_state_refs.len(), EXPECTED_REFERENCE_SERVICES);
    assert!(fixture.run.summary.invariant_results.iter().all(|result| result.passed));
    assert!(fixture.port_events.iter().any(|event| event.class == crate::fabric::FabricPortClass::Transport
        && event.fault == Some(SimulationFaultKind::Delay)));
    assert!(fixture.port_events.iter().all(|event| event.event_ref.starts_with("blake3:")));
    assert!(fixture.host_evidence_refs.iter().all(|reference| reference.starts_with("blake3:")));
    assert!(fixture.bundle.bundle_ref.starts_with("blake3:"));
    let services = fixture
        .observations
        .iter()
        .filter_map(|observation| observation.observation.service)
        .collect::<std::collections::BTreeSet<_>>();
    assert!(services.contains(&crate::fabric::ReferenceSystemKind::TransactionalKeyValue));
    assert!(services.contains(&crate::fabric::ReferenceSystemKind::ReplicatedLog));
    assert!(services.contains(&crate::fabric::ReferenceSystemKind::DistributedScheduler));
}

// r[verify molten.fabric_simulation.scheduler]
// r[verify molten.fabric_simulation.replay_shrink]
#[test]
fn reference_run_repeats_with_identical_world_trace_and_evidence_identity() {
    let first = run_reference_fixture().expect("first run");
    let replay = replay_reference_fixture(&first.run).expect("replay");

    assert!(replay.comparison.matches);
    assert!(replay.comparison.first_divergence.is_none());
    assert_eq!(first.world.world_ref, replay.replay.world.world_ref);
    assert_eq!(first.run.run_ref, replay.replay.run.run_ref);
    assert_eq!(first.bundle.bundle_ref, replay.replay.bundle.bundle_ref);
    assert_eq!(first.port_events, replay.replay.port_events);
    assert_eq!(first.observations, replay.replay.observations);
}

// r[verify molten.fabric_simulation.live_sim_differential]
// r[verify molten.fabric_simulation.claim_ladder]
#[test]
fn differential_is_contract_scoped_and_cannot_promote_itself_to_live() {
    let fixture = run_reference_fixture().expect("reference simulation");
    let evidence = ClaimEvidence {
        profile: SimulationClaimProfile::DeterministicWholeSystem,
        implementation_ref: fixture.world.admitted.manifest.runtime_ref.clone(),
        environment_ref: None,
        adapter_refs: fixture
            .world
            .admitted
            .manifest
            .port_profiles
            .iter()
            .map(|profile| profile.descriptor_ref.clone())
            .collect(),
        lifecycle_ref: None,
        fault_ref: Some(fixture.world.admitted.manifest.fault_plan_ref.clone()),
        operator_ref: None,
    };
    let promotion = claim_promotion(
        SimulationClaimProfile::DeterministicWholeSystem,
        SimulationClaimProfile::MultiProcessLive,
        &evidence,
    )
    .expect("canonical claim promotion decision");
    let text = crate::preserves_rail::to_text(&fixture.differential.value).expect("differential text");
    let promotion_text = crate::preserves_rail::to_text(&promotion.value).expect("promotion text");

    assert!(fixture.differential.equivalent);
    assert_ne!(fixture.differential.simulation_profile_ref, fixture.differential.live_profile_ref);
    assert!(text.contains("no-live-production-equivalence-claim"));
    assert_eq!(fixture.execution_differential.result_kind, "incomplete");
    assert_ne!(fixture.execution_differential.report_ref, fixture.differential.report_ref);
    assert_eq!(fixture.differential_evidence.structural_ref, fixture.differential.report_ref);
    assert_eq!(fixture.differential_evidence.execution_ref, fixture.execution_differential.report_ref);
    assert_eq!(fixture.differential_evidence.workload_ref, fixture.execution_differential.workload_ref);
    let execution_text = crate::preserves_rail::to_text(&fixture.execution_differential.value).expect("execution text");
    assert!(execution_text.contains("incomplete-is-not-agreement"));
    assert!(execution_text.contains("adapter-unavailable"));
    assert!(!promotion.decision.admitted);
    assert!(promotion.decision_ref.starts_with("blake3:"));
    assert!(promotion.decision.missing_evidence.contains(&"profile-specific-evidence"));
    assert!(promotion.decision.missing_evidence.contains(&"environment-evidence"));
    assert!(promotion.decision.missing_evidence.contains(&"lifecycle-evidence"));
    assert!(promotion.decision.missing_evidence.contains(&"operator-evidence"));
    assert!(promotion_text.contains("stronger-profile-cannot-use-simulation-label"));
}

// r[verify molten.fabric_simulation.operator_workflow]
// r[verify molten.fabric_simulation.evidence]
#[test]
fn run_readback_is_bounded_and_excludes_secret_payloads() {
    let fixture = run_reference_fixture().expect("reference simulation");
    let readback = parse_run_readback(&fixture.run.value).expect("run readback");
    let text = crate::preserves_rail::to_text(&fixture.run.value).expect("run text");

    assert_eq!(readback.decision, "pass");
    assert_eq!(readback.profile, "deterministic-whole-system");
    assert_eq!(readback.choice_count, EXPECTED_CHOICE_RECORDS as u64);
    assert_eq!(readback.event_count, EXPECTED_WORKLOAD_STEPS as u64);
    assert_eq!(readback.final_state_refs.len(), EXPECTED_REFERENCE_SERVICES);
    assert_eq!(readback.run_ref, fixture.run.run_ref);
    assert!(!text.contains("private-key"));
    assert!(!text.contains("bearer-token"));
    assert!(!text.contains("environment-variable"));
    assert!(!text.contains("secret-bytes"));
}

// r[verify molten.fabric_simulation.operator_workflow]
// r[verify molten.fabric_simulation.final_validation]
#[test]
fn malformed_run_decision_and_missing_adapter_fail_closed() {
    let fixture = run_reference_fixture().expect("reference simulation");
    let text = crate::preserves_rail::to_text(&fixture.run.value).expect("run text");
    let malformed_text = text.replacen("pass", "production-approved", 1);
    let malformed = crate::preserves_rail::parse_text(&malformed_text).expect("malformed syntax remains valid");
    let readback_error = parse_run_readback(&malformed).expect_err("unknown decision must deny");
    let mut manifest = fixture.world.admitted.manifest.clone();
    manifest
        .port_profiles
        .retain(|profile| profile.class != crate::fabric::FabricPortClass::DurableState);
    let world_error = admit_world(&manifest).expect_err("missing port must deny");

    assert!(readback_error.to_string().contains("unsupported simulation decision"));
    assert!(world_error.to_string().contains("MissingPortClass(DurableState)"));
}

// r[verify molten.fabric_simulation.manifest_admission_before_host_creation]
#[test]
fn reference_world_preflights_node_bound_before_host_creation() {
    let mut nodes_overflow = reference_world_manifest().expect("reference manifest");
    let mut unsupported = nodes_overflow.nodes[0].clone();
    unsupported.node_id = "unsupported-reference-node".to_string();
    unsupported.service_id = "unsupported-reference-kind".to_string();
    nodes_overflow.nodes.push(unsupported);
    for index in nodes_overflow.nodes.len()..=MAX_WORLD_NODES {
        let mut node = nodes_overflow.nodes[0].clone();
        node.node_id = format!("overflow-node-{index}");
        nodes_overflow.nodes.push(node);
    }
    assert_eq!(nodes_overflow.nodes.len(), MAX_WORLD_NODES + 1);
    let nodes_error = run_reference_world(&nodes_overflow, DEFAULT_REFERENCE_SEED)
        .expect_err("65 nodes must be denied before reference hosts are created");
    assert!(
        nodes_error.to_string().contains("TooManyItems { field: \"nodes\", actual: 65, maximum: 64 }"),
        "expected the core node admission error, got {nodes_error}"
    );
}

// r[verify molten.fabric_simulation.manifest_admission_before_host_creation]
#[test]
fn reference_world_preflights_workload_bound_before_host_creation() {
    let mut workload_overflow = reference_world_manifest().expect("reference manifest");
    workload_overflow.nodes[2].service_id = "unsupported-reference-kind".to_string();
    let template = workload_overflow.workload[0].clone();
    for index in workload_overflow.workload.len()..=MAX_WORLD_WORKLOAD_STEPS {
        let mut step = template.clone();
        step.sequence = u64::try_from(index).expect("workload index fits u64");
        workload_overflow.workload.push(step);
    }
    assert_eq!(workload_overflow.workload.len(), MAX_WORLD_WORKLOAD_STEPS + 1);
    workload_overflow.bounds.max_events =
        u64::try_from(workload_overflow.workload.len()).expect("workload count fits u64");
    let workload_error = run_reference_world(&workload_overflow, DEFAULT_REFERENCE_SEED)
        .expect_err("4097 steps must be denied before reference hosts are created");
    assert!(
        workload_error
            .to_string()
            .contains("TooManyItems { field: \"workload\", actual: 4097, maximum: 4096 }"),
        "expected the core workload admission error, got {workload_error}"
    );
}

// r[verify molten.fabric_simulation.manifest_admission_before_host_creation]
#[test]
fn reference_world_keeps_admitted_manifest_service_error_order() {
    let mut manifest = reference_world_manifest().expect("reference manifest");
    manifest.nodes[2].service_id = "unsupported-reference-kind".to_string();
    admit_world(&manifest).expect("the core does not require a reference implementation for each service");
    let error = run_reference_world(&manifest, DEFAULT_REFERENCE_SEED)
        .expect_err("admitted manifest with an unsupported reference service must still fail at host selection");
    assert!(
        error.to_string().contains("does not name a reference service"),
        "expected the prior reference-service error, got {error}"
    );
}

// r[verify molten.fabric_simulation.scheduler]
#[test]
fn reference_world_records_exactly_max_choices_and_denies_one_past() {
    let mut manifest = reference_world_manifest().expect("reference manifest");
    manifest.bounds.max_choices = u64::try_from(EXPECTED_CHOICE_RECORDS).expect("choice count fits u64");
    let run = run_reference_world(&manifest, DEFAULT_REFERENCE_SEED).expect("exact max-choices bound admits the run");
    assert_eq!(run.run.summary.choice_records.len(), EXPECTED_CHOICE_RECORDS);

    manifest.bounds.max_choices -= 1;
    let error = run_reference_world(&manifest, DEFAULT_REFERENCE_SEED)
        .expect_err("one choice past the max-choices bound denies the run");
    assert!(error.to_string().contains("ChoiceBoundExceeded"), "unexpected max-choices denial: {error}");
}
