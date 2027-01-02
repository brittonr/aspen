use super::super::*;

// r[impl molten.fabric_simulation.replay_shrink]
// r[impl molten.fabric_simulation.causal_exploration]
pub fn run_reference_shrink_fixture() -> crate::failures::Result<ReferenceShrinkFixture> {
    let mut manifest = reference_world_manifest()?;
    manifest.invariants.push(SimulationInvariant::ExtensionSemantic {
        service: crate::fabric::ReferenceSystemKind::TransactionalKeyValue,
        invariant_id: FIXTURE_FAILING_INVARIANT_ID.to_string(),
    });
    let original_world = admit_world(&manifest)?;
    let result = shrink_simulation_failure(&original_world.admitted.manifest, |candidate| {
        run_reference_world(&candidate.manifest, DEFAULT_REFERENCE_SEED)
            .ok()
            .and_then(|run| failure_fingerprint(&run.run.summary))
    })
    .map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("reference shrink fixture denied: {error:?}"))
    })?;
    let shrunk_world = admit_world(&result.world)?;
    let shrink = shrink(&original_world.world_ref, &shrunk_world, result)?;
    debug_assert!(!original_world.world_ref.is_empty());
    debug_assert!(!shrunk_world.world_ref.is_empty());
    Ok(ReferenceShrinkFixture {
        original_world,
        shrunk_world,
        shrink,
    })
}

pub(in super::super) fn prepare_reference_world() -> crate::failures::Result<PreparedReferenceWorld> {
    prepare_world_for_manifest(&reference_world_manifest()?)
}

// r[impl molten.fabric_simulation.manifest_admission_before_host_creation]
pub(in super::super) fn prepare_world_for_manifest(
    manifest: &SimulatedWorldManifest,
) -> crate::failures::Result<PreparedReferenceWorld> {
    let world = admit_world(manifest)?;
    let profiles = port_profiles();
    let descriptors = port_descriptors(&profiles);
    let operations = default_operations();
    let tier = crate::fabric::canonical_extension_tier_admission(&crate::fabric::ExtensionTierRequest {
        tier: crate::fabric::ExtensionTier::SystemExtension,
        requested_authorities: all_authorities(),
        admission_evidence: crate::fabric::REQUIRED_SYSTEM_EXTENSION_EVIDENCE.to_vec(),
    })?;
    let mut hosts = std::collections::BTreeMap::new();
    let mut admissions = std::collections::BTreeMap::new();
    for node in &manifest.nodes {
        let kind = service_kind_for_node(node)?;
        let implementation_ref = blake3_ref(format!("reference-implementation:{}", kind.as_str()).as_bytes());
        let input = baseline_manifest_input(kind, implementation_ref.clone(), &profiles)?;
        let admitted = crate::system_extension::admit_manifest(&input, &descriptors, &tier, &[
            crate::system_extension::ExecutionProfile::InProcessNative,
        ])?;
        let executor = ServiceExecutor::new(kind, operations_for_kind(&operations, kind), &profiles)?;
        let mut host = crate::system_extension::Dispatcher::new(admitted.clone(), executor)?;
        host.activate(FIRST_VIRTUAL_TICK)?;
        if hosts.insert(node.node_id.clone(), host).is_some() {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "duplicate reference node {}",
                node.node_id
            )));
        }
        if admissions.len() >= manifest.nodes.len() {
            return Err(crate::failures::Failure::invalid_harness(
                "reference world admits at most one extension admission per node",
            ));
        }
        admissions.insert(node.node_id.clone(), admitted);
    }
    debug_assert_eq!(hosts.len(), manifest.nodes.len());
    debug_assert_eq!(admissions.len(), manifest.nodes.len());
    Ok(PreparedReferenceWorld {
        world,
        hosts,
        admissions,
        profiles,
        operations,
    })
}

pub(in super::super) struct NodeServiceRef<'a> {
    pub(in super::super) service_id: &'a str,
    pub(in super::super) node_id: &'a str,
}

pub(in super::super) fn service_kind_for_node(
    node: &SimulatedNode,
) -> crate::failures::Result<crate::fabric::ReferenceSystemKind> {
    service_kind_for_service_id(NodeServiceRef {
        service_id: &node.service_id,
        node_id: &node.node_id,
    })
}

pub(in super::super) fn service_kind_for_service_id(
    node: NodeServiceRef<'_>,
) -> crate::failures::Result<crate::fabric::ReferenceSystemKind> {
    let kinds = [
        crate::fabric::ReferenceSystemKind::TransactionalKeyValue,
        crate::fabric::ReferenceSystemKind::ReplicatedLog,
        crate::fabric::ReferenceSystemKind::DistributedScheduler,
    ];
    kinds.into_iter().find(|kind| node.service_id.contains(kind.as_str())).ok_or_else(|| {
        crate::failures::Failure::invalid_harness(format!(
            "reference node {} does not name a reference service",
            node.node_id
        ))
    })
}

pub(in super::super) fn run_prepared_reference_world(
    mut prepared: PreparedReferenceWorld,
    seed: u64,
) -> crate::failures::Result<ReferenceFixtureRun> {
    let mut router = DeterministicPortRouter::new(&prepared.world);
    let mut trace = ProtocolTrace::begin(&prepared)?;
    let ReferenceChoiceTrace {
        scheduler,
        observations,
        choice_records,
        crash_recoveries,
    } = run_reference_choices(&mut prepared, &mut router, &mut trace, seed)?;
    let scheduler = finish_simulation_scheduler(&prepared.world.admitted, &scheduler).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("reference scheduler finish denied: {error:?}"))
    })?;
    let FinishedReferenceHosts {
        final_state_refs,
        host_evidence_refs,
        service_states,
    } = finish_reference_hosts(&mut prepared, &scheduler)?;
    let ReferenceRunVerdict {
        protocol,
        invariant_results,
        decision,
    } = judge_reference_run(&prepared, trace, &observations, &ProtocolRunContext {
        seed,
        scheduler: &scheduler,
        choice_records: &choice_records,
        is_disruptive_fault_fired: !crash_recoveries.is_empty(),
    })?;
    let resource_units = reference_resource_units(&prepared, &router, choice_records.len())?;
    let summary = SimulationRunSummary {
        decision,
        choice_records,
        invariant_results,
        final_state_refs,
        first_divergence: None,
        resource_units,
        virtual_ticks: scheduler.virtual_tick,
    };
    let observation_refs = observations.iter().map(|item| item.observation_ref.clone()).collect();
    let port_event_refs = router.events.iter().map(|item| item.event_ref.clone()).collect();
    let run = run(RunInput {
        world_ref: &prepared.world.world_ref,
        profile: SimulationClaimProfile::DeterministicWholeSystem,
        summary,
        observation_refs,
        port_event_refs,
        protocol: &protocol.status,
    })?;
    let bundle = repro_bundle(&prepared.world, &run, None)?;
    let differential = reference_contract_differential(&prepared.world)?;
    let execution_differential = reference_execution_differential(&prepared, &router.events)?;
    let differential_evidence = differential_evidence(DifferentialEvidenceInput {
        structural: &differential,
        execution: &execution_differential,
    })?;
    debug_assert!(!run.run_ref.is_empty());
    debug_assert!(!bundle.bundle_ref.is_empty());
    Ok(ReferenceFixtureRun {
        world: prepared.world,
        run,
        bundle,
        observations,
        port_events: router.events,
        differential,
        execution_differential,
        differential_evidence,
        host_evidence_refs,
        crash_recoveries,
        service_states,
        protocol,
    })
}

/// The scheduler state, observations, recorded choices, and crash recoveries of one seeded
/// reference run.
pub(in super::super) struct ReferenceChoiceTrace {
    pub(in super::super) scheduler: SimulationSchedulerState,
    pub(in super::super) observations: Vec<Observation>,
    pub(in super::super) choice_records: Vec<SchedulerChoiceRecord>,
    pub(in super::super) crash_recoveries: Vec<ReferenceCrashRecovery>,
}

/// Drives the seeded scheduler until no choice is eligible and no fault or port becomes ready
/// later.
pub(in super::super) fn run_reference_choices(
    prepared: &mut PreparedReferenceWorld,
    router: &mut DeterministicPortRouter,
    trace: &mut ProtocolTrace,
    seed: u64,
) -> crate::failures::Result<ReferenceChoiceTrace> {
    let mut pending = prepared.world.admitted.manifest.workload.clone();
    let mut scheduler = SimulationSchedulerState::initial();
    let mut observations = Vec::new();
    let mut choice_records = Vec::new();
    // The admitted `max-choices` bound caps the recorded scheduler choices (the core scheduler enforces
    // it too).
    let max_choice_records = usize::try_from(prepared.world.admitted.manifest.bounds.max_choices).map_err(|_| {
        crate::failures::Failure::invalid_harness("reference world max-choices bound does not fit usize")
    })?;
    let mut recovery = RecoveryProgress {
        fired_recovery_faults: std::collections::BTreeSet::new(),
        crash_recoveries: Vec::with_capacity(prepared.world.admitted.manifest.faults.len()),
    };
    let mut history_material = FIRST_HISTORY_MATERIAL.to_string();
    loop {
        router.begin_choice(ChoiceClock {
            position: scheduler.next_choice_position,
            virtual_tick: scheduler.virtual_tick,
        });
        router.step_boundary_faults();
        apply_due_recovery_faults(prepared, router, &scheduler, &mut recovery, trace)?;
        let mut eligible = eligible_choices(pending.first(), router, &scheduler);
        if eligible.is_empty() {
            let Some(next_tick) = next_readiness_tick(prepared, router, &scheduler, &recovery.fired_recovery_faults)
            else {
                break;
            };
            scheduler = advance_simulation_time(&prepared.world.admitted, &scheduler, next_tick).map_err(|error| {
                crate::failures::Failure::invalid_harness(format!("reference time advance denied: {error:?}"))
            })?;
            continue;
        }
        let mut transition = select_seeded_choice(&prepared.world.admitted, &scheduler, &mut eligible, seed)?;
        router.begin_choice(ChoiceClock {
            position: transition.record.position,
            virtual_tick: transition.next.virtual_tick,
        });
        router.step_boundary_faults();
        transition.record.semantic_output_ref = if transition.record.selected.kind == SchedulerChoiceKind::Runnable {
            let step = pending.remove(0);
            let mut context = WorkloadStepContext {
                prepared: &mut *prepared,
                router: &mut *router,
                observations: &mut observations,
                history_material: &mut history_material,
                trace: &mut *trace,
            };
            execute_workload_step(&mut context, &step, &transition)?
        } else {
            execute_port_choice(router, &transition)?
        };
        if choice_records.len() >= max_choice_records {
            return Err(crate::failures::Failure::invalid_harness(
                "reference world records at most max-choices scheduler choices",
            ));
        }
        choice_records.push(transition.record);
        scheduler = transition.next;
    }
    debug_assert!(choice_records.len() <= max_choice_records);
    debug_assert!(pending.is_empty());
    Ok(ReferenceChoiceTrace {
        scheduler,
        observations,
        choice_records,
        crash_recoveries: recovery.crash_recoveries,
    })
}

fn select_seeded_choice(
    admitted: &AdmittedSimulatedWorld,
    scheduler: &SimulationSchedulerState,
    eligible: &mut [EligibleChoice],
    seed: u64,
) -> crate::failures::Result<SimulationSchedulerTransition> {
    eligible.sort();
    let eligible_count = crate::bounded::u64_from_usize(eligible.len(), "seeded eligible count")?;
    let seeded_index = seeded_selection_index(molten_core::fabric_simulation::SeededSelectionInput {
        seed,
        position: scheduler.next_choice_position,
        eligible_count,
    });
    let recorded_choice_id =
        eligible[crate::bounded::usize_from_u64(seeded_index, "seeded choice index")?].choice_id.clone();
    select_simulation_choice(admitted, scheduler, eligible, Some(&recorded_choice_id))
        .map_err(|error| crate::failures::Failure::invalid_harness(format!("reference scheduler denied: {error:?}")))
}
