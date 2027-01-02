#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod audits;
mod crosscheck;
mod intake;
mod ledgers;
mod links;
mod outcomes;

use super::*;

const TEST_DIGEST_HEX_LENGTH: usize = 64;
const TEST_MAX_CHOICES: u64 = 64;
const TEST_MAX_EVENTS: u64 = 64;
const TEST_MAX_TICKS: u64 = 1_024;
const TEST_MAX_TRACE_BYTES: u64 = 65_536;
const TEST_MAX_RESOURCE_UNITS: u64 = 1_024;
const TEST_MAX_SHRINK_ATTEMPTS: u64 = 64;
const TEST_GENERATION: u64 = 1;
const NEXT_GENERATION: u64 = 2;
const FIRST_READY_TICK: u64 = 3;
const SECOND_READY_TICK: u64 = 5;
const EXPECTED_NODE_COUNT: usize = 3;
const EXPLORATION_SEED_A: u64 = 0;
const EXPLORATION_SEED_B: u64 = 1;
const EXPECTED_PORT_COUNT: usize = REQUIRED_SIMULATION_PORT_CLASS_COUNT;
const EXPECTED_WORKLOAD_COUNT: usize = 3;
const EXPECTED_FAULT_KIND_COUNT: usize = 17;
const FIRST_STATE_VERSION: u64 = 1;
const FIRST_LOG_OFFSET: u64 = 0;
const FIRST_REPLICATED_OFFSET: u64 = 0;

fn content_ref(character: char) -> String {
    format!("blake3:{}", character.to_string().repeat(TEST_DIGEST_HEX_LENGTH))
}

fn engine_identity() -> ExtensionEngineIdentity {
    ExtensionEngineIdentity {
        implementation_ref: content_ref('a'),
        manifest_ref: content_ref('b'),
        callback_dispatcher_ref: content_ref('c'),
        protocol_core_ref: content_ref('d'),
        state_machine_ref: content_ref('e'),
        schema_set_ref: content_ref('f'),
        port_contract_set_ref: content_ref('1'),
    }
}

struct NodeSpec<'a> {
    node_id: &'a str,
    service_id: &'a str,
}

fn node(spec: NodeSpec<'_>) -> SimulatedNode {
    let identity = engine_identity();
    debug_assert!(!spec.node_id.is_empty());
    debug_assert!(!spec.service_id.is_empty());
    SimulatedNode {
        node_id: spec.node_id.to_string(),
        extension_id: format!("molten.reference.{}", spec.node_id),
        service_id: spec.service_id.to_string(),
        generation: TEST_GENERATION,
        initial_state_ref: content_ref('2'),
        membership_view_ref: content_ref('3'),
        placement_ref: content_ref('4'),
        consistency_profile_ref: content_ref('5'),
        same_core: SameEngineWitness {
            simulation: identity.clone(),
            live: identity,
        },
        required_port_classes: vec![
            crate::fabric::FabricPortClass::DurableState,
            crate::fabric::FabricPortClass::Transport,
            crate::fabric::FabricPortClass::Scheduling,
        ],
    }
}

fn port_profile(class: crate::fabric::FabricPortClass) -> SimulatedPortProfile {
    SimulatedPortProfile {
        class,
        port_id: format!("molten.fabric.simulation.{}", class.as_str()),
        version: FABRIC_SIMULATION_PORT_VERSION.to_string(),
        implementation_profile: FABRIC_SIMULATION_PROFILE_ID.to_string(),
        descriptor_ref: content_ref('6'),
        command_schema_ref: format!("molten.fabric.simulation.{}.command.v1", class.as_str()),
        event_schema_ref: format!("molten.fabric.simulation.{}.event.v1", class.as_str()),
        deterministic: true,
        declared_faults: vec![
            SimulationFaultKind::Delay,
            SimulationFaultKind::Drop,
            SimulationFaultKind::Crash,
            SimulationFaultKind::Restart,
            SimulationFaultKind::CapacityExhaustion,
        ],
    }
}

fn valid_workload() -> Vec<SimulationWorkloadStep> {
    vec![
        SimulationWorkloadStep {
            sequence: 0,
            node_id: "node-a".to_string(),
            request_ref: content_ref('7'),
            service: crate::fabric::ReferenceSystemKind::TransactionalKeyValue,
            expected_failure_class: None,
        },
        SimulationWorkloadStep {
            sequence: 1,
            node_id: "node-b".to_string(),
            request_ref: content_ref('8'),
            service: crate::fabric::ReferenceSystemKind::ReplicatedLog,
            expected_failure_class: None,
        },
        SimulationWorkloadStep {
            sequence: 2,
            node_id: "node-c".to_string(),
            request_ref: content_ref('9'),
            service: crate::fabric::ReferenceSystemKind::DistributedScheduler,
            expected_failure_class: None,
        },
    ]
}

fn valid_invariants() -> Vec<SimulationInvariant> {
    let mut invariants =
        REQUIRED_UNIVERSAL_INVARIANTS.into_iter().map(SimulationInvariant::Universal).collect::<Vec<_>>();
    invariants.extend([
        SimulationInvariant::ExtensionSemantic {
            service: crate::fabric::ReferenceSystemKind::TransactionalKeyValue,
            invariant_id: "transaction-version-monotonic".to_string(),
        },
        SimulationInvariant::ExtensionSemantic {
            service: crate::fabric::ReferenceSystemKind::ReplicatedLog,
            invariant_id: "log-offsets-contiguous".to_string(),
        },
        SimulationInvariant::ExtensionSemantic {
            service: crate::fabric::ReferenceSystemKind::DistributedScheduler,
            invariant_id: "single-authoritative-completion".to_string(),
        },
    ]);
    invariants
}

fn valid_world() -> SimulatedWorldManifest {
    let nodes = vec![
        node(NodeSpec {
            node_id: "node-a",
            service_id: "molten.reference.transactional-key-value",
        }),
        node(NodeSpec {
            node_id: "node-b",
            service_id: "molten.reference.replicated-log",
        }),
        node(NodeSpec {
            node_id: "node-c",
            service_id: "molten.reference.distributed-scheduler",
        }),
    ];
    debug_assert_eq!(nodes.len(), EXPECTED_NODE_COUNT);
    debug_assert_eq!(REQUIRED_SIMULATION_PORT_CLASSES.len(), EXPECTED_PORT_COUNT);
    SimulatedWorldManifest {
        schema: FABRIC_SIMULATION_WORLD_SCHEMA.to_string(),
        runtime_ref: content_ref('a'),
        scheduler_input_ref: content_ref('b'),
        entropy_input_ref: content_ref('c'),
        authority_ref: content_ref('d'),
        policy_ref: content_ref('e'),
        initial_durable_state_ref: content_ref('f'),
        resource_profile_ref: content_ref('1'),
        workload_ref: content_ref('2'),
        fault_plan_ref: content_ref('3'),
        invariant_set_ref: content_ref('4'),
        nodes,
        port_profiles: REQUIRED_SIMULATION_PORT_CLASSES.into_iter().map(port_profile).collect(),
        workload: valid_workload(),
        faults: vec![SimulationFaultAction {
            fault_id: "delay-node-a".to_string(),
            kind: SimulationFaultKind::Delay,
            target: "node-a".to_string(),
            boundary: crate::fabric::FabricPortClass::Transport,
            activate_at_choice: 0,
            duration_choices: Some(1),
            resource_cost: UNIT_RESOURCE_COST,
            expected_observation: "transport-delay".to_string(),
            direct_extension_state_mutation: false,
        }],
        invariants: valid_invariants(),
        bounds: SimulationBounds {
            max_choices: TEST_MAX_CHOICES,
            max_events: TEST_MAX_EVENTS,
            max_virtual_ticks: TEST_MAX_TICKS,
            max_trace_bytes: TEST_MAX_TRACE_BYTES,
            max_resource_units: TEST_MAX_RESOURCE_UNITS,
            max_shrink_attempts: TEST_MAX_SHRINK_ATTEMPTS,
        },
        claim_profile: SimulationClaimProfile::DeterministicWholeSystem,
        non_claims: REQUIRED_SIMULATION_NON_CLAIMS.to_vec(),
        ambient_inputs: Vec::new(),
    }
}

fn local_result(rule: &str, verdict: crate::protocol_oracle::OracleVerdict) -> crate::protocol_oracle::SafetyResult {
    crate::protocol_oracle::SafetyResult {
        level: crate::protocol_oracle::SafetyLevel::Local,
        service: crate::fabric::ReferenceSystemKind::TransactionalKeyValue.as_str().to_string(),
        rule: rule.to_string(),
        verdict,
    }
}

fn fault_boundary(kind: SimulationFaultKind) -> crate::fabric::FabricPortClass {
    match kind {
        SimulationFaultKind::Delay
        | SimulationFaultKind::Drop
        | SimulationFaultKind::Duplicate
        | SimulationFaultKind::Reorder
        | SimulationFaultKind::Partition
        | SimulationFaultKind::Reset => crate::fabric::FabricPortClass::Transport,
        SimulationFaultKind::BoundedCorruption
        | SimulationFaultKind::CapacityExhaustion
        | SimulationFaultKind::Crash => crate::fabric::FabricPortClass::DurableState,
        SimulationFaultKind::Pause | SimulationFaultKind::Restart => crate::fabric::FabricPortClass::Supervision,
        SimulationFaultKind::ClockSkew | SimulationFaultKind::ClockJump => crate::fabric::FabricPortClass::Time,
        SimulationFaultKind::AuthorityRevocation => crate::fabric::FabricPortClass::Authority,
        SimulationFaultKind::MembershipChange => crate::fabric::FabricPortClass::Membership,
        SimulationFaultKind::PlacementReplacement => crate::fabric::FabricPortClass::Placement,
        SimulationFaultKind::ConsistencyQuorumLoss => crate::fabric::FabricPortClass::Consistency,
    }
}

fn observation(sequence: u64, ambient_effect: bool) -> SimulationObservation {
    SimulationObservation {
        sequence,
        node_id: "node-a".to_string(),
        service: Some(crate::fabric::ReferenceSystemKind::TransactionalKeyValue),
        generation: TEST_GENERATION,
        state_ref: content_ref('a'),
        history_ref: content_ref('b'),
        port_event_ref: content_ref('c'),
        ambient_effect,
        stale_generation_mutation: false,
        resource_bound_bypass: false,
        port_state_machine_violation: false,
        terminal_cleanup_complete: true,
        projection_ref: content_ref('d'),
    }
}

fn scheduler_operations_to_owner_returns() -> Vec<DistributedSchedulerOperation> {
    vec![
        DistributedSchedulerOperation::Submit {
            job_id: "job-a".to_string(),
        },
        DistributedSchedulerOperation::Lease {
            job_id: "job-a".to_string(),
            owner: "worker-a".to_string(),
        },
        DistributedSchedulerOperation::Failover {
            job_id: "job-a".to_string(),
            next_owner: "worker-b".to_string(),
        },
        DistributedSchedulerOperation::Failover {
            job_id: "job-a".to_string(),
            next_owner: "worker-a".to_string(),
        },
    ]
}

fn scheduler_owner_returns_state() -> ReferenceServiceState {
    scheduler_operations_to_owner_returns().into_iter().fold(
        initial_reference_state(crate::fabric::ReferenceSystemKind::DistributedScheduler),
        |state, operation| {
            apply_reference_operation(&state, &ReferenceServiceOperation::DistributedScheduler(operation))
                .expect("admitted scheduler operation")
                .next
        },
    )
}
