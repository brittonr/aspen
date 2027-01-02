use super::super::*;

// r[impl molten.fabric_simulation.protocol_projection]
// The protocol projections of one reference run.
//
// Every participant projects its initial state, each admitted workload
// transition, and each recovery from the durable image. Projections are
// canonical values from the reference extension's projector, never debug text.
// Work counters are recorded cumulatively at each workload step.

/// The per-participant progress a trace tracks.
#[derive(Debug, Clone, Copy, Default)]
pub(in super::super) struct ParticipantTrack {
    pub(in super::super) next_source_sequence: u64,
    pub(in super::super) applied_transitions: u64,
    pub(in super::super) generation: u64,
}

/// The projections and work counters of one reference run.
#[derive(Debug, Default)]
pub(in super::super) struct ProtocolTrace {
    pub(in super::super) projections: Vec<molten_core::protocol_oracle::ProtocolProjection>,
    pub(in super::super) tracks: std::collections::BTreeMap<String, ParticipantTrack>,
    pub(in super::super) counters: Vec<molten_core::protocol_oracle::CounterObservation>,
    pub(in super::super) next_run_sequence: u64,
    pub(in super::super) projected_bytes: u64,
}

/// One workload step a trace projects.
pub(in super::super) struct StepProjection<'a> {
    pub(in super::super) step: &'a SimulationWorkloadStep,
    pub(in super::super) choice: &'a EligibleChoice,
    pub(in super::super) operations: &'a [(crate::fabric::ReferenceSystemKind, String, ReferenceServiceOperation)],
    pub(in super::super) transition: &'a ReferenceServiceTransition,
    pub(in super::super) history_ref: &'a str,
    pub(in super::super) router: &'a DeterministicPortRouter,
}

/// One projection the trace records.
pub(in super::super) struct ProjectionRecord<'a> {
    pub(in super::super) participant: &'a str,
    pub(in super::super) generation: u64,
    pub(in super::super) choice_ref: String,
    pub(in super::super) class: molten_core::protocol_oracle::TransitionClass,
    pub(in super::super) state: &'a ReferenceServiceState,
    pub(in super::super) history_ref: String,
    pub(in super::super) durability: molten_core::protocol_oracle::DurabilityFact,
    pub(in super::super) reported: Vec<String>,
}

/// The cumulative port and storage work of a run at one step.
pub(in super::super) struct WorkObservation {
    pub(in super::super) port_events: u64,
    pub(in super::super) storage_submissions: u64,
}

impl ProtocolTrace {
    /// Project every participant's initial state.
    pub(in super::super) fn begin(prepared: &PreparedReferenceWorld) -> crate::failures::Result<Self> {
        let mut trace = Self::default();
        for (node_id, host) in &prepared.hosts {
            trace.record(ProjectionRecord {
                participant: node_id,
                generation: 0,
                choice_ref: blake3_ref(format!("protocol-initial:{node_id}").as_bytes()),
                class: molten_core::protocol_oracle::TransitionClass::Initial,
                state: host.executor().state(),
                history_ref: blake3_ref(FIRST_HISTORY_MATERIAL.as_bytes()),
                durability: molten_core::protocol_oracle::DurabilityFact::Durable,
                reported: Vec::new(),
            })?;
        }
        Ok(trace)
    }

    /// Record one projection and return its canonical ref.
    pub(in super::super) fn record(&mut self, record: ProjectionRecord<'_>) -> crate::failures::Result<String> {
        let track = self.tracks.entry(record.participant.to_string()).or_default();
        if record.class == molten_core::protocol_oracle::TransitionClass::Applied {
            track.applied_transitions = track.applied_transitions.saturating_add(1);
        }
        track.generation = track.generation.max(record.generation);
        let state = reference_state_value(record.state);
        let projection = molten_core::protocol_oracle::ProtocolProjection {
            protocol: REFERENCE_PROTOCOL.to_string(),
            service: record.state.kind().as_str().to_string(),
            participant: record.participant.to_string(),
            generation: track.generation,
            source_sequence: track.next_source_sequence,
            run_sequence: self.next_run_sequence,
            scheduler_choice_ref: record.choice_ref,
            transition_class: record.class,
            logical_position: reference_logical_position(record.state, track.applied_transitions),
            state_ref: molten_core::protocol_oracle::state_ref_of(&state),
            state,
            physical_ref: None,
            history_ref: record.history_ref,
            durability: record.durability,
            progress: track.applied_transitions,
            completeness: molten_core::protocol_oracle::ObservationCompleteness::Complete,
            reported_invariants: record.reported,
        };
        track.next_source_sequence = track.next_source_sequence.saturating_add(1);
        self.next_run_sequence = self.next_run_sequence.saturating_add(1);
        let encoded = molten_core::protocol_oracle::encode_canonical(&molten_core::protocol_oracle::projection_value(
            &projection,
        ));
        let encoded_bytes = u64::try_from(encoded.len())
            .map_err(|_| crate::failures::Failure::invalid_harness("protocol projection size overflow"))?;
        self.projected_bytes = self.projected_bytes.saturating_add(encoded_bytes);
        let projection_ref = molten_core::protocol_oracle::projection_ref(&projection);
        self.projections.push(projection);
        debug_assert!(!projection_ref.is_empty());
        debug_assert!(!self.projections.is_empty());
        Ok(projection_ref)
    }

    /// Project one admitted workload transition and record the run's cumulative work.
    pub(in super::super) fn record_step(&mut self, input: &StepProjection<'_>) -> crate::failures::Result<String> {
        let operation = input
            .operations
            .iter()
            .find(|(kind, request_ref, _)| *kind == input.step.service && *request_ref == input.step.request_ref)
            .map(|(_, _, operation)| operation)
            .ok_or_else(|| crate::failures::Failure::invalid_harness("reference step names no registered operation"))?;
        let projection_ref = self.record(ProjectionRecord {
            participant: &input.step.node_id,
            generation: input.choice.generation,
            choice_ref: blake3_ref(input.choice.choice_id.as_bytes()),
            class: reference_transition_class(operation, input.transition.decision),
            state: &input.transition.next,
            history_ref: input.history_ref.to_string(),
            durability: molten_core::protocol_oracle::DurabilityFact::Volatile,
            reported: input.transition.semantic_invariants.iter().map(|name| (*name).to_string()).collect(),
        })?;
        self.record_work(&WorkObservation {
            port_events: u64::try_from(input.router.events().len())
                .map_err(|_| crate::failures::Failure::invalid_harness("port event count overflow"))?,
            storage_submissions: input.router.next_submission_ordinal,
        });
        debug_assert!(!projection_ref.is_empty());
        debug_assert!(!self.counters.is_empty());
        Ok(projection_ref)
    }

    /// Project every rebuilt participant after a recovery from the durable image.
    pub(in super::super) fn record_recovery(
        &mut self,
        prepared: &PreparedReferenceWorld,
        fault_id: &str,
        replayed: &std::collections::BTreeMap<String, u64>,
    ) -> crate::failures::Result<()> {
        for (node_id, host) in &prepared.hosts {
            let track = self.tracks.entry(node_id.clone()).or_default();
            track.applied_transitions = replayed.get(node_id).copied().ok_or_else(|| {
                crate::failures::Failure::invalid_harness(format!("recovery replayed no count for {node_id}"))
            })?;
            let generation = track.generation;
            self.record(ProjectionRecord {
                participant: node_id,
                generation,
                choice_ref: blake3_ref(format!("protocol-recovery:{fault_id}").as_bytes()),
                class: molten_core::protocol_oracle::TransitionClass::Recovered,
                state: host.executor().state(),
                history_ref: blake3_ref(format!("protocol-recovery:{fault_id}:{node_id}").as_bytes()),
                durability: molten_core::protocol_oracle::DurabilityFact::Recovered,
                reported: Vec::new(),
            })?;
        }
        debug_assert!(!fault_id.is_empty());
        debug_assert!(self.tracks.len() >= prepared.hosts.len());
        Ok(())
    }

    /// Record the cumulative work counters after one workload step.
    pub(in super::super) fn record_work(&mut self, work: &WorkObservation) {
        let before = self.counters.len();
        let generation = self.tracks.values().map(|track| track.generation).fold(0, u64::max);
        self.counters.extend([
            counter_observation("transitions", CounterReading {
                generation,
                value: self.next_run_sequence,
            }),
            counter_observation("port-events", CounterReading {
                generation,
                value: work.port_events,
            }),
            counter_observation("storage-operations", CounterReading {
                generation,
                value: work.storage_submissions,
            }),
            counter_observation("copied-bytes", CounterReading {
                generation,
                value: self.projected_bytes,
            }),
        ]);
        debug_assert_eq!(self.counters.len(), before.saturating_add(4));
        debug_assert!(self.counters.len() >= 4);
    }
}

struct CounterReading {
    generation: u64,
    value: u64,
}

fn counter_observation(name: &str, reading: CounterReading) -> molten_core::protocol_oracle::CounterObservation {
    molten_core::protocol_oracle::CounterObservation {
        name: name.to_string(),
        generation: reading.generation,
        value: reading.value,
    }
}

/// The recovery bookkeeping of one run: fired faults and recoveries.
pub(in super::super) struct RecoveryProgress {
    pub(in super::super) fired_recovery_faults: std::collections::BTreeSet<String>,
    pub(in super::super) crash_recoveries: Vec<ReferenceCrashRecovery>,
}

/// The workload, storage, and transport choices eligible at the scheduler's tick.
pub(in super::super) fn eligible_choices(
    next_step: Option<&SimulationWorkloadStep>,
    router: &DeterministicPortRouter,
    scheduler: &SimulationSchedulerState,
) -> Vec<EligibleChoice> {
    let mut eligible = Vec::with_capacity(8);
    eligible.extend(next_step.map(workload_choice));
    eligible.extend(router.storage().eligible_completions(scheduler.virtual_tick));
    eligible.extend(router.transport().eligible_deliveries(scheduler.virtual_tick));
    eligible
}

/// Applies every crash or restart fault whose activation choice or tick has been reached,
/// rebuilding the hosts from the durable image and projecting each recovered participant.
pub(in super::super) fn apply_due_recovery_faults(
    prepared: &mut PreparedReferenceWorld,
    router: &mut DeterministicPortRouter,
    scheduler: &SimulationSchedulerState,
    progress: &mut RecoveryProgress,
    trace: &mut ProtocolTrace,
) -> crate::failures::Result<()> {
    for fault in prepared.world.admitted.manifest.faults.clone() {
        if !matches!(fault.kind, SimulationFaultKind::Crash | SimulationFaultKind::Restart)
            || (scheduler.next_choice_position < fault.activate_at_choice
                && scheduler.virtual_tick < fault.activate_at_choice)
        {
            continue;
        }
        progress.fired_recovery_faults.insert(fault.fault_id.clone());
        let recovery = router.apply_crash(&fault).map_err(|error| {
            crate::failures::Failure::invalid_harness(format!("reference crash recovery denied: {error:?}"))
        })?;
        let replayed = rebuild_hosts_from_image(prepared, router.storage().durable_image())?;
        trace.record_recovery(prepared, &fault.fault_id, &replayed)?;
        crate::bounded::VecSink::push_item(&mut progress.crash_recoveries, recovery);
    }
    Ok(())
}

pub(in super::super) fn workload_choice(step: &SimulationWorkloadStep) -> EligibleChoice {
    EligibleChoice {
        kind: SchedulerChoiceKind::Runnable,
        choice_id: workload_choice_id(step.sequence),
        node_id: step.node_id.clone(),
        generation: INITIAL_EXTENSION_GENERATION,
        ready_at_tick: FIRST_VIRTUAL_TICK,
    }
}
