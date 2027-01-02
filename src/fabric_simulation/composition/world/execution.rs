use super::super::*;

/// The earliest future tick at which storage, transport, or an unfired crash or restart fault
/// becomes ready.
pub(in super::super) fn next_readiness_tick(
    prepared: &PreparedReferenceWorld,
    router: &DeterministicPortRouter,
    scheduler: &SimulationSchedulerState,
    fired_recovery_faults: &std::collections::BTreeSet<String>,
) -> Option<u64> {
    let mut readiness = Vec::new();
    readiness.extend(router.storage().next_readiness(scheduler.virtual_tick));
    readiness.extend(router.transport().next_readiness(scheduler.virtual_tick));
    readiness.extend(
        prepared
            .world
            .admitted
            .manifest
            .faults
            .iter()
            .filter(|fault| {
                matches!(fault.kind, SimulationFaultKind::Crash | SimulationFaultKind::Restart)
                    && !fired_recovery_faults.contains(&fault.fault_id)
            })
            .map(|fault| fault.activate_at_choice),
    );
    readiness.into_iter().filter(|tick| *tick > scheduler.virtual_tick).min()
}

/// Completes the selected storage operation or delivers the selected message and returns its
/// semantic output.
pub(in super::super) fn execute_port_choice(
    router: &mut DeterministicPortRouter,
    transition: &SimulationSchedulerTransition,
) -> crate::failures::Result<String> {
    let selected = &transition.record.selected;
    debug_assert!(!selected.choice_id.is_empty());
    debug_assert!(transition.record.position <= transition.next.next_choice_position);
    match selected.kind {
        SchedulerChoiceKind::StorageCompletion => {
            let operation = router
                .storage()
                .submitted()
                .iter()
                .find(|operation| storage_completion_choice_id(&operation.operation_id) == selected.choice_id)
                .cloned()
                .ok_or_else(|| crate::failures::Failure::invalid_harness("selected storage completion disappeared"))?;
            router.complete_storage_head(&operation.operation_id).map_err(|error| {
                crate::failures::Failure::invalid_harness(format!("reference storage completion denied: {error:?}"))
            })
        }
        SchedulerChoiceKind::MessageDelivery => {
            let transmission = router
                .transport()
                .pending()
                .iter()
                .find(|transmission| message_delivery_choice_id(&transmission.transmission_id) == selected.choice_id)
                .cloned()
                .ok_or_else(|| crate::failures::Failure::invalid_harness("selected transport delivery disappeared"))?;
            router.deliver_transmission(&transmission.transmission_id).map_err(|error| {
                crate::failures::Failure::invalid_harness(format!("reference transport delivery denied: {error:?}"))
            })
        }
        other => Err(crate::failures::Failure::invalid_harness(format!(
            "reference runner cannot execute scheduler choice kind {}",
            other.as_str()
        ))),
    }
}

/// The sorted final state refs, sorted evidence refs, and durable service states of the shut-down
/// hosts.
pub(in super::super) struct FinishedReferenceHosts {
    pub(in super::super) final_state_refs: Vec<String>,
    pub(in super::super) host_evidence_refs: Vec<String>,
    pub(in super::super) service_states: std::collections::BTreeMap<String, ReferenceServiceState>,
}

/// Drains and shuts down every host, returning their sorted final state refs, sorted evidence refs,
/// and durable service states.
pub(in super::super) fn finish_reference_hosts(
    prepared: &mut PreparedReferenceWorld,
    scheduler: &SimulationSchedulerState,
) -> crate::failures::Result<FinishedReferenceHosts> {
    let host_count = prepared.hosts.len();
    let mut final_state_refs = Vec::with_capacity(host_count);
    let mut host_evidence_refs = Vec::new();
    let mut service_states = std::collections::BTreeMap::new();
    for (node_id, host) in prepared.hosts.iter_mut() {
        host.drain(scheduler.virtual_tick)?;
        host.shutdown(scheduler.virtual_tick)?;
        final_state_refs.push(reference_state_ref(host.executor().state()));
        if service_states.len() >= host_count {
            return Err(crate::failures::Failure::invalid_harness(
                "reference world reports at most one durable service state per host",
            ));
        }
        service_states.insert(node_id.clone(), host.executor().state().clone());
        collect_host_evidence_refs(&mut host_evidence_refs, host);
    }
    final_state_refs.sort();
    host_evidence_refs.sort();
    debug_assert_eq!(final_state_refs.len(), host_count);
    debug_assert_eq!(service_states.len(), host_count);
    Ok(FinishedReferenceHosts {
        final_state_refs,
        host_evidence_refs,
        service_states,
    })
}

fn collect_host_evidence_refs(target: &mut Vec<String>, host: &crate::system_extension::Dispatcher<ServiceExecutor>) {
    let host_evidence = host.evidence();
    target.reserve(host_evidence.len());
    target.extend(host_evidence.iter().map(|item| item.evidence_ref().to_string()));
}

/// The router's resource units plus a fixed increment per recorded choice, within the admitted
/// envelope.
pub(in super::super) fn reference_resource_units(
    prepared: &PreparedReferenceWorld,
    router: &DeterministicPortRouter,
    choice_count: usize,
) -> crate::failures::Result<u64> {
    let choice_resource_units = u64::try_from(choice_count)
        .map_err(|_| crate::failures::Failure::invalid_harness("reference choice resource count overflow"))?
        .checked_mul(RUN_RESOURCE_INCREMENT)
        .ok_or_else(|| {
            crate::failures::Failure::invalid_harness("reference choice resource multiplication overflow")
        })?;
    let resource_units = router
        .resource_units()
        .checked_add(choice_resource_units)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("reference run resource count overflow"))?;
    if resource_units > prepared.world.admitted.manifest.bounds.max_resource_units {
        return Err(crate::failures::Failure::invalid_harness("reference run exceeded its resource envelope"));
    }
    Ok(resource_units)
}

pub(in super::super) struct WorkloadStepContext<'a> {
    pub(in super::super) prepared: &'a mut PreparedReferenceWorld,
    pub(in super::super) router: &'a mut DeterministicPortRouter,
    pub(in super::super) observations: &'a mut Vec<Observation>,
    pub(in super::super) history_material: &'a mut String,
    pub(in super::super) trace: &'a mut ProtocolTrace,
}

pub(in super::super) fn execute_workload_step(
    context: &mut WorkloadStepContext<'_>,
    step: &SimulationWorkloadStep,
    transition: &SimulationSchedulerTransition,
) -> crate::failures::Result<String> {
    let WorkloadStepContext {
        prepared,
        router,
        observations,
        history_material,
        trace,
    } = context;
    router.set_dispatching(DispatchTarget {
        node_id: &step.node_id,
        request_ref: &step.request_ref,
    });
    let host = prepared
        .hosts
        .get_mut(&step.node_id)
        .ok_or_else(|| crate::failures::Failure::invalid_harness(format!("missing reference host {}", step.node_id)))?;
    let (receipt, outcome) =
        match host.dispatch_request(&step.request_ref, crate::system_extension::DispatchBudget {
            accounted_bytes: REFERENCE_REQUEST_BYTES,
            logical_tick: transition.next.virtual_tick,
        })? {
            crate::system_extension::DispatchResult::Executed { receipt, outcome, .. } => (receipt, outcome),
            other => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "reference request did not execute through the system-extension host: {other:?}"
                )));
            }
        };
    let completions = host.route_approved_effects(&receipt, &mut **router)?;
    if completions.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(
            "reference request did not cross a deterministic fabric port",
        ));
    }
    let semantic_output_ref = outcome.output_refs.first().cloned().ok_or_else(|| {
        crate::failures::Failure::invalid_harness("reference callback returned no decision output ref")
    })?;
    let reference_transition = host.executor().last_transition().ok_or_else(|| {
        crate::failures::Failure::invalid_harness("reference executor did not retain its pure transition")
    })?;
    let state_ref = outcome
        .state_ref
        .clone()
        .ok_or_else(|| crate::failures::Failure::invalid_harness("reference callback returned no state ref"))?;
    history_material.push_str(&state_ref);
    history_material.push_str(&transition.record.selected.choice_id);
    let history_ref = blake3_ref(history_material.as_bytes());
    let port_event_ref =
        router.events().last().map(|event| event.event_ref.clone()).ok_or_else(|| {
            crate::failures::Failure::invalid_harness("reference route emitted no canonical port event")
        })?;
    let projection_ref = trace.record_step(&StepProjection {
        step,
        choice: &transition.record.selected,
        operations: &prepared.operations,
        transition: reference_transition,
        history_ref: &history_ref,
        router,
    })?;
    observations.push(workload_observation(step, transition.record.selected.generation, WorkloadObservationRefs {
        state_ref,
        history_ref,
        port_event_ref,
        projection_ref,
    })?);
    debug_assert!(!completions.is_empty());
    debug_assert!(!semantic_output_ref.is_empty());
    Ok(semantic_output_ref)
}

// r[impl molten.fabric_simulation.stateful_storage]
pub(in super::super) fn rebuild_hosts_from_image(
    prepared: &mut PreparedReferenceWorld,
    image: &SimulatedDurableImage,
) -> crate::failures::Result<std::collections::BTreeMap<String, u64>> {
    let node_ids = prepared.hosts.keys().cloned().collect::<Vec<_>>();
    let mut replayed = Vec::with_capacity(node_ids.len());
    for node_id in node_ids {
        let Some(admitted) = prepared.admissions.get(&node_id).cloned() else {
            continue;
        };
        let kind = service_kind_for_service_id(NodeServiceRef {
            service_id: &admitted.manifest().service_id,
            node_id: &node_id,
        })?;
        let mut state = initial_reference_state(kind);
        let mut applied = 0_u64;
        for entry in image.entries() {
            let Some((_, _, operation)) = prepared
                .operations
                .iter()
                .find(|(operation_kind, request_ref, _)| *operation_kind == kind && request_ref == &entry.request_ref)
            else {
                continue;
            };
            let transition = apply_reference_operation(&state, operation).map_err(|error| {
                crate::failures::Failure::invalid_harness(format!("durable image replay denied: {error:?}"))
            })?;
            if transition.decision == ReferenceTransitionDecision::Applied {
                applied = applied.saturating_add(1);
            }
            state = transition.next;
        }
        replayed.push((node_id.clone(), applied));
        let executor = ServiceExecutor::recovered(
            kind,
            operations_for_kind(&prepared.operations, kind),
            &prepared.profiles,
            state,
        )?;
        let mut host = crate::system_extension::Dispatcher::new(admitted, executor)?;
        host.activate(FIRST_VIRTUAL_TICK)?;
        prepared.hosts.insert(node_id, host);
    }
    debug_assert!(replayed.len() <= prepared.hosts.len());
    debug_assert!(!prepared.hosts.is_empty());
    Ok(replayed.into_iter().collect())
}

pub(in super::super) fn reference_contract_differential(
    world: &SimulatedWorld,
) -> crate::failures::Result<Differential> {
    let simulation_profile_ref = blake3_ref(FABRIC_SIMULATION_PROFILE_ID.as_bytes());
    let live_profile_ref = blake3_ref(b"reviewed-live-port-contract-profile-v1");
    let shared_contract_ref = blake3_ref(b"fabric-port-command-event-contract-set-v1");
    let trace_refs = world
        .admitted
        .manifest
        .port_profiles
        .iter()
        .map(|p| {
            let key = format!("{}:{}:{}:{}", p.class.as_str(), p.port_id, p.command_schema_ref, p.event_schema_ref);
            blake3_ref(key.as_bytes())
        })
        .collect::<Vec<_>>();
    debug_assert_ne!(simulation_profile_ref, live_profile_ref);
    debug_assert_eq!(trace_refs.len(), world.admitted.manifest.port_profiles.len());
    differential(DifferentialInput {
        simulation_profile_ref: &simulation_profile_ref,
        live_profile_ref: &live_profile_ref,
        shared_contract_ref: &shared_contract_ref,
        simulation_trace_refs: &trace_refs,
        live_trace_refs: &trace_refs,
        normalized_difference_refs: Vec::new(),
    })
}
