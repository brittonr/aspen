//! Observer path, run-manifest bounds and fault outcomes of one retained guest run.

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(super) struct CompletenessFacts {
    pub observation_mode: &'static str,
    pub observations: u64,
    pub final_drains: u64,
    pub dropped: u64,
    pub protocol_rejections: u64,
}

/// Lossless observation, zero dropped events, no relay rejections, and exactly one final drain per
/// profile participant that accounts for that participant's last relayed sequence.
// r[impl molten.consensus.chaoscontrol_chain_observation]
pub(super) fn completeness(
    expected: &super::ExpectedGuestExecution,
    run: &super::RunConfig,
    records: &[chaoscontrol_smr::observation::ProtocolObservation],
    drains: &[chaoscontrol_smr::observation::Drain],
) -> Result<CompletenessFacts, super::ImportIssue> {
    let participants = &expected.protocol.participants;
    let is_rejected = run.protocol_rejections.iter().any(|vm| {
        [
            vm.byte_bound,
            vm.drain_bound,
            vm.malformed,
            vm.record_bound,
            vm.scheduler_claimed,
        ]
        .iter()
        .any(|count| *count != 0)
    });
    if expected.workload.observation_mode != chaoscontrol_smr::ObservationMode::Lossless
        || is_rejected
        || run.protocol_rejections.len() != participants.len()
        || drains.len() != participants.len()
        || records.iter().any(|record| record.dropped != 0)
    {
        return Err(super::ImportIssue::Observer);
    }
    for participant in participants {
        let mut matching = drains.iter().filter(|drain| drain.participant_ref == participant.participant_ref);
        let drain = matching.next().ok_or(super::ImportIssue::Observer)?;
        let last = records
            .iter()
            .filter(|record| record.participant_ref == participant.participant_ref)
            .map(|record| record.source_sequence)
            .max()
            .unwrap_or(0);
        if matching.next().is_some()
            || drain.producer_ref != participant.producer_ref
            || drain.generation != participant.generation
            || drain.dropped != 0
            || !drain.final_drain
            || drain.last_sequence != last
        {
            return Err(super::ImportIssue::Observer);
        }
    }
    let observations = u64::try_from(records.len()).map_err(|_| super::ImportIssue::Bounds)?;
    let final_drains = u64::try_from(drains.len()).map_err(|_| super::ImportIssue::Bounds)?;
    if run.observations != observations || run.drains != final_drains {
        return Err(super::ImportIssue::Observer);
    }
    Ok(CompletenessFacts {
        observation_mode: "lossless",
        observations,
        final_drains,
        dropped: 0,
        protocol_rejections: 0,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(super) struct RunFacts {
    pub seed: u64,
    pub vms: u64,
    pub vcpus_per_vm: u64,
    pub origin: String,
    pub ticks_requested: u64,
    pub ticks_run: u64,
    pub setup_ticks_run: u64,
    pub setup_snapshot: bool,
}

/// The run manifest's bounds: one single-vCPU VM per participant, the expected seed, a completed
/// setup barrier, an uninterrupted run inside its tick budget and an explicit origin.
pub(super) fn run(
    expected: &super::ExpectedGuestExecution,
    run: &super::RunConfig,
    vcpus_per_guest: u32,
    schedule_name: Option<&str>,
) -> Result<RunFacts, super::ImportIssue> {
    let vms = u64::try_from(expected.protocol.participants.len()).map_err(|_| super::ImportIssue::Bounds)?;
    let is_setup_complete = run.setup_complete.len() == expected.protocol.participants.len()
        && run.setup_complete.iter().all(|complete| *complete);
    let is_origin_admitted = match (run.origin.as_str(), &run.replay_of) {
        ("boot", None) => true,
        ("setup-snapshot", Some(_)) => run.setup_snapshot.is_some(),
        _ => false,
    };
    if run.schema != super::RUN_CONFIG_SCHEMA
        || run.vms != vms
        || run.vcpus_per_vm != u64::from(vcpus_per_guest)
        || run.seed != expected.seed
        || run.interrupted
        || run.random_faults
        || run.ticks_run > run.ticks_requested
        || run.setup_ticks_run > run.setup_ticks
        || (run.setup_barrier && !is_setup_complete)
        || !is_origin_admitted
        || run.fault_schedule.as_deref() != schedule_name
    {
        return Err(super::ImportIssue::Run);
    }
    Ok(RunFacts {
        seed: run.seed,
        vms: run.vms,
        vcpus_per_vm: run.vcpus_per_vm,
        origin: run.origin.clone(),
        ticks_requested: run.ticks_requested,
        ticks_run: run.ticks_run,
        setup_ticks_run: run.setup_ticks_run,
        setup_snapshot: run.setup_snapshot.is_some(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(super) struct ScheduledFact {
    pub at_tick: u64,
    pub label: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(super) struct FaultFacts {
    pub schedule_ref: Option<String>,
    pub faults: Vec<ScheduledFact>,
    pub process_faults: Vec<super::ProcessFault>,
    pub counters: Option<super::FaultCounters>,
}

/// The schedule must be the independently expected one, and every scheduled VMM fault must have
/// been selected, found applicable and applied, with no rejection or failed application; every
/// scheduled process fault must have been queued. A selected fault is never presented as applied.
// r[impl molten.consensus.chaoscontrol_fault_profile]
pub(super) fn faults(
    expected: &super::ExpectedGuestExecution,
    run: &super::RunConfig,
    schedule: Option<(&str, &str)>,
    outcomes: Option<&str>,
) -> Result<FaultFacts, super::ImportIssue> {
    if expected.fault_schedule_ref.as_deref() != schedule.map(|(digest, _)| digest) {
        return Err(super::ImportIssue::Profile);
    }
    let Some((digest, text)) = schedule else {
        if outcomes.is_some() || run.process_faults_queued != 0 {
            return Err(super::ImportIssue::Fault);
        }
        return Ok(FaultFacts {
            schedule_ref: None,
            faults: Vec::new(),
            process_faults: Vec::new(),
            counters: None,
        });
    };
    let schedule: super::FaultSchedule =
        super::super::admission::decode_bounded(text.as_bytes(), super::MAX_GUEST_MEMBER_BYTES)?;
    let outcomes: super::FaultOutcomes = super::super::admission::decode_bounded(
        outcomes.ok_or(super::ImportIssue::Fault)?.as_bytes(),
        super::MAX_GUEST_MEMBER_BYTES,
    )?;
    let scheduled = u64::try_from(schedule.faults.len()).map_err(|_| super::ImportIssue::Bounds)?;
    let processes = u64::try_from(schedule.process_faults.len()).map_err(|_| super::ImportIssue::Bounds)?;
    let counters = &outcomes.counters;
    if schedule.schema != super::FAULT_SCHEDULE_SCHEMA
        || scheduled.saturating_add(processes) > expected.workload.bounds.maximum_fault_actions
        || counters.selected != scheduled
        || counters.applicable != scheduled
        || counters.applied != scheduled
        || counters.application_failed != 0
        || counters.rejected != 0
        || run.process_faults_queued != processes
    {
        return Err(super::ImportIssue::Fault);
    }
    let faults = schedule
        .faults
        .iter()
        .map(|fault| {
            Ok(ScheduledFact {
                at_tick: fault.at_tick,
                label: fault.label.clone(),
                kind: fault_kind(&fault.fault)?,
            })
        })
        .collect::<Result<Vec<_>, super::ImportIssue>>()?;
    Ok(FaultFacts {
        schedule_ref: Some(digest.to_owned()),
        faults,
        process_faults: schedule.process_faults,
        counters: Some(outcomes.counters),
    })
}

fn fault_kind(fault: &serde_json::Value) -> Result<String, super::ImportIssue> {
    match fault {
        serde_json::Value::String(kind) => Ok(kind.clone()),
        serde_json::Value::Object(fields) if fields.len() == 1 => {
            fields.keys().next().cloned().ok_or(super::ImportIssue::Fault)
        }
        _ => Err(super::ImportIssue::Fault),
    }
}
