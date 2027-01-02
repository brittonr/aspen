use molten_core::world_faults::*;

use super::*;

#[derive(Debug, Clone)]
pub struct FaultHarnessOutcome {
    pub receipt: ChaosConformanceReceipt,
    pub record: CanonicalFaultReceipt,
    pub persisted_receipt_ref: String,
}

// r[impl molten.world_faults.interruption]
// r[impl molten.world_faults.recovery]
// r[impl molten.world_faults.receipt]
// r[impl molten.observations.stream]
pub fn run_fault_conformance(
    inventory: &ChaosMutationInventory,
    profile: &ChaosSpec,
    ports: FaultHarnessAdapters<'_>,
) -> molten_node_host::error::Result<FaultHarnessOutcome> {
    core_issues(
        validate_chaos_mutation_manifest(inventory, &registered_chaos_mutation_names()),
        "world mutation inventory",
    )?;
    core_issues(validate_chaos_profile(profile), "world fault profile")?;

    let support = inventory
        .rows
        .iter()
        .map(|row| (row.mutation, row.support))
        .collect::<std::collections::BTreeMap<_, _>>();
    let mut observations = Vec::with_capacity(profile.limits.max_observations);
    let mut restart_count = 0_u32;
    for case in &profile.cases {
        if support.get(&case.mutation) == Some(&TamperSupport::UnsupportedIndependentWitness) {
            continue;
        }
        let interruption = ports.fault_control.interrupt(case)?;
        if matches!(case.phase, FaultPhase::ProcessRestart | FaultPhase::RecoveryReadBack) {
            restart_count = restart_count.saturating_add(1);
            if restart_count > profile.limits.max_restarts {
                return Err(molten_node_host::error::Failure::invalid_harness("world fault restart bound exceeded"));
            }
            ports.restart.restart(case)?;
        }
        let read_back = ports.durable_observation.read_back(case)?;
        let owner_decision = ports.owner_decision.decide(case, interruption, &read_back)?;
        observations.push(ChaosOperationSighting {
            case_id: case.case_id.clone(),
            operation_id: case.operation_id.clone(),
            phase: case.phase,
            submission: interruption.submission,
            response: interruption.response,
            read_back,
            owner_decision,
            whole_store_rollback: interruption.whole_store_rollback,
            cleanup_authorized: interruption.cleanup_authorized,
        });
    }

    let schedules = run_schedules(profile, ports.concurrent_schedule)?;

    if restart_count >= profile.limits.max_restarts {
        return Err(molten_node_host::error::Failure::invalid_harness("world fault subscriber restart bound exceeded"));
    }
    let subscriber = drill_committed_listener_case(&profile.subscriber)
        .map_err(|issues| core_error("committed subscriber fault case", issues))?;
    let receipt = build_chaos_compliance_receipt(inventory, profile, &observations, schedules, Some(subscriber))
        .map_err(|issues| core_error("world fault conformance", issues))?;
    let record = canonical_fault_receipt(&receipt, profile)?;
    let persisted_receipt_ref = ports.receipts.publish_receipt(&record)?;
    if persisted_receipt_ref != record.record_ref {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world fault receipt port returned a crossed record identity",
        ));
    }
    debug_assert_eq!(persisted_receipt_ref, record.record_ref);
    debug_assert!(restart_count <= profile.limits.max_restarts);
    Ok(FaultHarnessOutcome {
        receipt,
        record,
        persisted_receipt_ref,
    })
}

fn run_schedules(
    profile: &ChaosSpec,
    concurrent_schedule: &mut dyn WorldConcurrentSchedulePort,
) -> molten_node_host::error::Result<Vec<ConcurrentScheduleResult>> {
    let mut schedules = Vec::with_capacity(profile.schedules.len());
    for schedule in &profile.schedules {
        if schedule.mutation == ChaosTamperKind::Witness {
            schedules.push(evaluate_concurrent_timetable(schedule, Vec::new(), Vec::new()));
            continue;
        }
        let positions = schedule.steps.iter().map(|step| step.position).collect::<std::collections::BTreeSet<_>>();
        let eligible =
            positions.into_iter().map(|position| eligible_chaos_choices(schedule, position)).collect::<Vec<_>>();
        let execution = concurrent_schedule.execute_schedule(schedule, &eligible)?;
        schedules.push(evaluate_concurrent_timetable(schedule, execution.observations, execution.scheduler_choices));
    }
    Ok(schedules)
}

fn core_issues(issues: Vec<ChaosError>, context: &str) -> molten_node_host::error::Result<()> {
    if issues.is_empty() {
        Ok(())
    } else {
        Err(core_error(context, issues))
    }
}

fn core_error(context: &str, issues: Vec<ChaosError>) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("{context} denied: {issues:?}"))
}
