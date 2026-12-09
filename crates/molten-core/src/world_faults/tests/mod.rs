#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod matrix;
mod receipts;
mod recovery;

use super::*;
use crate::fabric_simulation::AdmittedSimulatedWorld;
use crate::fabric_simulation::ExtensionCoreIdentity;
use crate::fabric_simulation::SameCoreWitness;
use crate::fabric_simulation::SimulatedNode;
use crate::fabric_simulation::SimulatedWorldManifest;
use crate::fabric_simulation::SimulationBounds;
use crate::fabric_simulation::SimulationClaimProfile;
use crate::fabric_simulation::SimulationSchedulerState;
use crate::fabric_simulation::select_simulation_choice;

const TEST_SOURCE_REVISION: &str = "06cd7ca465550d2a35e0511cbbd7989e434d8f51";
const TEST_MAX_CHOICES: u64 = 128;
const TEST_MAX_EVENTS: u64 = 128;
const TEST_MAX_TICKS: u64 = 128;
const TEST_MAX_TRACE_BYTES: u64 = 65_536;
const TEST_MAX_RESOURCE_UNITS: u64 = 128;
const TEST_MAX_SHRINK_ATTEMPTS: u64 = 16;
const TEST_IDENTITY_BYTE: u8 = 7;
const TEST_SECOND_IDENTITY_BYTE: u8 = 8;
const TEST_THIRD_IDENTITY_BYTE: u8 = 9;
const TEST_FOURTH_IDENTITY_BYTE: u8 = 10;
const TEST_FIFTH_IDENTITY_BYTE: u8 = 11;
const TEST_SIXTH_IDENTITY_BYTE: u8 = 12;
const TEST_DIGEST_BYTES: usize = 32;
const TEST_OPERATION_BOUND: u32 = 2;
const TEST_PREREQUISITE_BOUND: u32 = 2;
const TEST_REVISION: u64 = 4;
const TEST_GENERATION: u64 = 1;

fn passing_observations(profile: &WorldFaultProfile) -> Vec<WorldOperationObservation> {
    profile
        .cases
        .iter()
        .filter(|case| case.mutation != WorldMutationKind::Witness)
        .map(passing_observation)
        .collect()
}

fn passing_observation(case: &WorldFaultCase) -> WorldOperationObservation {
    let is_complete = case.expected_decision == RecoveryClass::AlreadyComplete;
    let is_before_submit = case.phase == FaultPhase::BeforeSubmit;
    WorldOperationObservation {
        case_id: case.case_id.clone(),
        operation_id: case.operation_id.clone(),
        phase: case.phase,
        submission: if is_before_submit {
            SubmissionObservation::NotSubmitted
        } else if is_complete {
            SubmissionObservation::DurablySubmitted
        } else {
            SubmissionObservation::PossiblySubmitted
        },
        response: if case.phase == FaultPhase::LostResponse {
            ResponseObservation::Lost
        } else if is_complete {
            ResponseObservation::Received
        } else {
            ResponseObservation::NotExpected
        },
        read_back: DurableReadBack {
            status: if is_complete {
                DurableReadBackStatus::Applied
            } else if is_before_submit {
                DurableReadBackStatus::Prior
            } else {
                DurableReadBackStatus::Missing
            },
            state_ref: if is_complete || is_before_submit {
                Some(reference(&format!("{}:state", case.case_id)))
            } else {
                None
            },
            record_ref: if is_complete {
                Some(reference(&format!("{}:record", case.case_id)))
            } else {
                None
            },
            observed_generation: if is_complete || is_before_submit {
                Some(case.expected_generation)
            } else {
                None
            },
            independent_witness: false,
        },
        owner_decision: case.expected_decision,
        whole_store_rollback: false,
        cleanup_authorized: false,
    }
}

fn passing_schedules(profile: &WorldFaultProfile) -> Vec<ConcurrentScheduleResult> {
    profile
        .schedules
        .iter()
        .map(|schedule| {
            if schedule.mutation == WorldMutationKind::Witness {
                return evaluate_concurrent_schedule(schedule, Vec::new(), all_schedule_choices(schedule));
            }
            let operations = schedule_operations(schedule);
            let release_count =
                u32::from(matches!(schedule.mutation, WorldMutationKind::Promotion | WorldMutationKind::Outbox));
            evaluate_concurrent_schedule(
                schedule,
                vec![
                    concurrent_observation(schedule, &operations[0], ConcurrentOutcome::Applied, release_count),
                    concurrent_observation(schedule, &operations[1], ConcurrentOutcome::Stale, 0),
                ],
                all_schedule_choices(schedule),
            )
        })
        .collect()
}

fn schedule_operations(schedule: &ConcurrentSchedule) -> Vec<String> {
    let mut operations = schedule.steps.iter().map(|step| step.operation_id.clone()).collect::<Vec<_>>();
    operations.sort();
    operations.dedup();
    assert_eq!(operations.len(), WORLD_FAULT_CONTENDER_COUNT);
    operations
}

fn concurrent_observation(
    schedule: &ConcurrentSchedule,
    operation_id: &str,
    outcome: ConcurrentOutcome,
    effect_release_count: u32,
) -> ConcurrentOperationObservation {
    let step = schedule.steps.iter().find(|step| step.operation_id == operation_id).expect("schedule operation");
    ConcurrentOperationObservation {
        operation_id: operation_id.to_string(),
        mutation: schedule.mutation,
        expected_generation: step.expected_generation,
        pre_state_ref: step.pre_state_ref.clone(),
        outcome,
        effect_release_count,
    }
}

fn all_schedule_choices(schedule: &ConcurrentSchedule) -> Vec<crate::fabric_simulation::EligibleChoice> {
    let mut choices = Vec::new();
    for position in [
        WORLD_FAULT_SCHEDULE_FIRST_POSITION,
        WORLD_FAULT_SCHEDULE_SECOND_POSITION,
        WORLD_FAULT_SCHEDULE_THIRD_POSITION,
        WORLD_FAULT_SCHEDULE_FOURTH_POSITION,
    ] {
        choices.extend(eligible_world_fault_choices(schedule, position));
    }
    choices
}

fn scheduler_world() -> AdmittedSimulatedWorld {
    let identity = ExtensionCoreIdentity {
        implementation_ref: reference("implementation"),
        manifest_ref: reference("manifest"),
        callback_dispatcher_ref: reference("dispatcher"),
        protocol_core_ref: reference("protocol"),
        state_machine_ref: reference("state-machine"),
        schema_set_ref: reference("schema-set"),
        port_contract_set_ref: reference("port-contract-set"),
    };
    let node = |node_id: &str| SimulatedNode {
        node_id: node_id.to_string(),
        extension_id: format!("world-fault-{node_id}"),
        service_id: "world-fault-conformance".to_string(),
        generation: WORLD_FAULT_NODE_GENERATION,
        initial_state_ref: reference(&format!("{node_id}:state")),
        membership_view_ref: reference(&format!("{node_id}:membership")),
        placement_ref: reference(&format!("{node_id}:placement")),
        consistency_profile_ref: reference(&format!("{node_id}:consistency")),
        same_core: SameCoreWitness {
            simulation: identity.clone(),
            live: identity.clone(),
        },
        required_port_classes: Vec::new(),
    };
    AdmittedSimulatedWorld {
        manifest: SimulatedWorldManifest {
            schema: crate::fabric_simulation::FABRIC_SIMULATION_WORLD_SCHEMA.to_string(),
            runtime_ref: reference("runtime"),
            scheduler_input_ref: reference("scheduler-input"),
            entropy_input_ref: reference("entropy-input"),
            authority_ref: reference("authority"),
            policy_ref: reference("policy"),
            initial_durable_state_ref: reference("durable-state"),
            resource_profile_ref: reference("resource-profile"),
            workload_ref: reference("workload"),
            fault_plan_ref: reference("fault-plan"),
            invariant_set_ref: reference("invariants"),
            nodes: vec![node("node-a"), node("node-b")],
            port_profiles: Vec::new(),
            workload: Vec::new(),
            faults: Vec::new(),
            invariants: Vec::new(),
            bounds: SimulationBounds {
                max_choices: TEST_MAX_CHOICES,
                max_events: TEST_MAX_EVENTS,
                max_virtual_ticks: TEST_MAX_TICKS,
                max_trace_bytes: TEST_MAX_TRACE_BYTES,
                max_resource_units: TEST_MAX_RESOURCE_UNITS,
                max_shrink_attempts: TEST_MAX_SHRINK_ATTEMPTS,
            },
            claim_profile: SimulationClaimProfile::PureModel,
            non_claims: Vec::new(),
            ambient_inputs: Vec::new(),
        },
        installed: None,
    }
}
