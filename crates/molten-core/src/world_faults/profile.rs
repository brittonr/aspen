use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const FIRST_CONTENDER_SUFFIX: &str = "left";
const SECOND_CONTENDER_SUFFIX: &str = "right";
const FIRST_NODE_ID: &str = "node-a";
const SECOND_NODE_ID: &str = "node-b";
const PROFILE_NAME: &str = "local-deterministic-process-restart-v2";
const ADAPTER_PROFILE: &str = "deterministic-semantic-phase-v1";

// r[impl molten.world_faults.profile]
pub fn standard_chaos_spec(source_revision: &str) -> Result<ChaosSpec, Vec<ChaosError>> {
    let inventory = standard_chaos_mutation_manifest();
    let inventory_ref = identify_chaos_mutation_inventory(&inventory)?;
    let adapters = inventory.rows.iter().map(adapter_binding).collect::<Vec<_>>();
    let cases = inventory
        .rows
        .iter()
        .flat_map(|row| row.required_phases.iter().map(|phase| fault_case(row, *phase)))
        .collect::<Vec<_>>();
    let schedules = ChaosTamperKind::CONCURRENT.into_iter().map(concurrent_schedule).collect::<Vec<_>>();
    let profile = ChaosSpec {
        schema: WORLD_FAULT_PROFILE_SCHEMA,
        profile_name: PROFILE_NAME.to_string(),
        source_revision: source_revision.to_string(),
        inventory_ref,
        adapters,
        limits: ChaosLimits::standard(),
        cases,
        schedules,
        subscriber: CommittedSubscriberCase {
            case_id: "committed-subscriber:publication-before-ack".to_string(),
            phase: FaultPhase::BeforeResponse,
            service_id: "service:committed-subscriber".to_string(),
            stream_epoch: 1,
            event_count: 3,
            buffer_bound: 1,
        },
    };
    debug_assert_eq!(profile.adapters.len(), inventory.rows.len());
    debug_assert_eq!(profile.schedules.len(), ChaosTamperKind::CONCURRENT.len());
    let issues = validate_chaos_profile(&profile);
    if issues.is_empty() { Ok(profile) } else { Err(issues) }
}

pub const fn expected_recovery_for_phase(phase: FaultPhase) -> RecoveryClass {
    match phase {
        FaultPhase::Uninterrupted
        | FaultPhase::AfterDurableWrite
        | FaultPhase::BeforeResponse
        | FaultPhase::RecoveryReadBack => RecoveryClass::AlreadyComplete,
        FaultPhase::BeforeSubmit => RecoveryClass::SafeToRetry,
        FaultPhase::AfterPossibleSubmit | FaultPhase::LostResponse | FaultPhase::ProcessRestart => {
            RecoveryClass::Uncertain
        }
    }
}

fn adapter_binding(row: &ChaosMutationCovenant) -> ChaosAdapterBinding {
    let owner = row.owner;
    ChaosAdapterBinding {
        adapter_id: format!("{}-fault-adapter", owner.as_str()),
        owner,
        profile: if row.support == TamperSupport::Supported {
            ADAPTER_PROFILE.to_string()
        } else {
            "unsupported-independent-witness".to_string()
        },
        implementation_ref: reference(&format!("{}:implementation", owner.as_str())),
        semantic_phase_map_ref: reference(&format!("{}:semantic-phase-map", owner.as_str())),
    }
}

fn fault_case(row: &ChaosMutationCovenant, phase: FaultPhase) -> ChaosCase {
    let mutation = row.mutation;
    let expected_decision = if row.support == TamperSupport::UnsupportedIndependentWitness {
        RecoveryClass::ManualReview
    } else {
        expected_recovery_for_phase(phase)
    };
    ChaosCase {
        case_id: format!("{}:{}", mutation.as_str(), phase.as_str()),
        mutation,
        operation_id: reference(&format!("{}:operation", mutation.as_str())),
        phase,
        adapter_id: format!("{}-fault-adapter", row.owner.as_str()),
        expected_generation: WORLD_FAULT_OPERATION_GENERATION,
        pre_state_ref: reference(&format!("{}:pre-state", mutation.as_str())),
        expected_decision,
    }
}

struct ScheduleContenders<'a> {
    mutation: ChaosTamperKind,
    first_operation: &'a str,
    second_operation: &'a str,
    pre_state_ref: &'a str,
}

impl ScheduleContenders<'_> {
    fn push_pair(&self, steps: &mut Vec<ConcurrentScheduleStep>, position: u32, interleaving: InterleavingPoint) {
        steps.push(self.step(position, interleaving, (self.first_operation, FIRST_NODE_ID)));
        steps.push(self.step(position, interleaving, (self.second_operation, SECOND_NODE_ID)));
    }

    fn step(&self, position: u32, interleaving: InterleavingPoint, contender: (&str, &str)) -> ConcurrentScheduleStep {
        let (operation_id, node_id) = contender;
        ConcurrentScheduleStep {
            position,
            operation_id: operation_id.to_string(),
            mutation: self.mutation,
            expected_generation: WORLD_FAULT_OPERATION_GENERATION,
            pre_state_ref: self.pre_state_ref.to_string(),
            interleaving,
            node_id: node_id.to_string(),
            node_generation: WORLD_FAULT_NODE_GENERATION,
        }
    }
}

fn concurrent_schedule(mutation: ChaosTamperKind) -> ConcurrentSchedule {
    let first_operation = reference(&format!("{}:{FIRST_CONTENDER_SUFFIX}", mutation.as_str()));
    let second_operation = reference(&format!("{}:{SECOND_CONTENDER_SUFFIX}", mutation.as_str()));
    let pre_state_ref = reference(&format!("{}:concurrent-pre-state", mutation.as_str()));
    let contenders = ScheduleContenders {
        mutation,
        first_operation: &first_operation,
        second_operation: &second_operation,
        pre_state_ref: &pre_state_ref,
    };
    let mut steps = Vec::with_capacity(WORLD_FAULT_STEPS_PER_SCHEDULE);
    contenders.push_pair(&mut steps, WORLD_FAULT_SCHEDULE_FIRST_POSITION, InterleavingPoint::Prepare);
    contenders.push_pair(&mut steps, WORLD_FAULT_SCHEDULE_SECOND_POSITION, InterleavingPoint::CurrentFactRecheck);
    contenders.push_pair(&mut steps, WORLD_FAULT_SCHEDULE_THIRD_POSITION, InterleavingPoint::BeforeLinearization);
    contenders.push_pair(&mut steps, WORLD_FAULT_SCHEDULE_FOURTH_POSITION, InterleavingPoint::DurableReadBack);
    debug_assert_eq!(steps.len(), WORLD_FAULT_STEPS_PER_SCHEDULE);
    debug_assert_ne!(first_operation, second_operation);
    ConcurrentSchedule {
        schedule_id: format!("{}-generation-race-v1", mutation.as_str()),
        mutation,
        steps,
    }
}
