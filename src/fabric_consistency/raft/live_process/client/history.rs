use super::*;

mod evidence;

pub(super) fn collect(
    input: &crate::fabric_simulation::bounded_client::Input,
    directory: &std::path::Path,
    executed_requests: Vec<String>,
) -> crate::failures::Result<crate::fabric_simulation::bounded_client::History> {
    let input_ref = crate::fabric_simulation::bounded_client::input_ref(input)?;
    let mut records = Vec::with_capacity(input.participants.len());
    for participant in &input.participants {
        let sample_path = directory.join(format!("{participant}-client-checkpoint.preserves"));
        if !sample_path.try_exists().map_err(crate::failures::Failure::from)? {
            continue;
        }
        records.push(observe_participant(input, directory, participant)?);
    }
    evidence::validate_owner_cohort(&records)?;
    let participants = records.into_iter().map(|(participant, _owner)| participant).collect::<Vec<_>>();
    let is_applied = input.participants[1..]
        .iter()
        .all(|participant| directory.join(format!("{participant}-client-fault-applied.preserves")).is_file());
    debug_assert!(!input_ref.is_empty());
    debug_assert!(participants.len() <= input.participants.len());
    Ok(crate::fabric_simulation::bounded_client::History {
        input_ref,
        executed_requests,
        fault: if is_applied {
            crate::fabric_simulation::bounded_client::FaultApplication::Applied
        } else {
            crate::fabric_simulation::bounded_client::FaultApplication::Requested
        },
        participants,
        deployed_control: input.control,
        is_control_reached: evidence::reached(input, directory)?,
    })
}

fn observe_participant(
    input: &crate::fabric_simulation::bounded_client::Input,
    directory: &std::path::Path,
    participant: &str,
) -> crate::failures::Result<(crate::fabric_simulation::bounded_client::Participant, Observation)> {
    let sample = read_value(&directory.join(format!("{participant}-client-checkpoint.preserves")))?;
    let fields = crate::codec::simple_record_fields(&sample, "molten-client-native-sample-v1", 10)?;
    let input_ref = crate::fabric_simulation::bounded_client::input_ref(input)?;
    let owner = read_value(&directory.join(format!("{participant}-client-checkpoint-owner.preserves")))?;
    let active = parse(&owner)?;
    let receipt_ref = crate::codec::canonical_hash(&owner)?;
    let sample_request = canonical::required_string(&fields[2], "application request")?;
    let query = evidence::ParticipantQuery {
        participant,
        input_ref: &input_ref,
    };
    let is_bound = evidence::is_checkpoint_bound(
        &fields,
        evidence::CheckpointBinding {
            input_ref: &input_ref,
            participant,
            receipt_ref: &receipt_ref,
            sample_request: &sample_request,
        },
        &active,
    )?;
    let (terminal, recovery, reopen_term) = load_terminal_and_recovery(directory, participant, query)?;
    let (ticks, start_term, end_term, is_fault_off) =
        observed_horizon(directory, participant, input, reopen_term, terminal.as_ref().map(|terminal| terminal.term))?;
    let health = evidence::parse_health(&fields[5])?;
    let health = if let Some(terminal) = &terminal {
        evidence::terminal_health(directory, query, terminal, health)?
    } else {
        health
    };
    let is_terminal_bound =
        terminal.as_ref().is_none_or(|terminal| evidence::is_terminal_bound(terminal, &active, participant));
    debug_assert!(!receipt_ref.is_empty());
    debug_assert!(!sample_request.is_empty());
    let participant = crate::fabric_simulation::bounded_client::Participant {
        participant: participant.to_string(),
        receipt_ref,
        request_ref: sample_request,
        is_receipt_bound: is_bound && is_terminal_bound,
        is_ready: active.process_id > 0,
        has_membership: active
            .admitted_voters
            .iter()
            .map(String::as_str)
            .eq(crate::fabric_simulation::bounded_client::CLIENT_PARTICIPANTS),
        acknowledged: active.request_completed,
        application_count: crate::fabric_simulation::bounded_client::unsigned_integer(&fields[3])?,
        snapshot_restored: active.application_restored,
        recovered_acknowledgement: terminal.as_ref().is_some_and(|terminal| terminal.request_completed),
        // Native readback observes visibility. It does not claim machine-loss
        // synchronization merely because a process crash/reopen succeeded.
        persistence: (active.durable_record_count > 0 || active.durable_snapshot_count > 0)
            .then_some(crate::fabric_durability::PersistenceObservation::AppliedProcessVisible),
        requested_durability: crate::fabric_durability::DurabilityLevel::ProcessLoss,
        health_before: health,
        recovery,
        start_term,
        end_term,
        observed_ticks: ticks,
        is_fault_off,
    };
    Ok((participant, active))
}

fn load_terminal_and_recovery(
    directory: &std::path::Path,
    participant: &str,
    query: evidence::ParticipantQuery<'_>,
) -> crate::failures::Result<(Option<Observation>, crate::fabric_simulation::bounded_client::RecoverySource, Option<u64>)>
{
    let terminal_path = path(directory, participant);
    let terminal = if terminal_path.try_exists().map_err(crate::failures::Failure::from)? {
        Some(parse(&read_value(&terminal_path)?)?)
    } else {
        None
    };
    let recovery_path = directory.join(format!("{participant}-client-reopen.preserves"));
    let (recovery, reopen_term) = if recovery_path.try_exists().map_err(crate::failures::Failure::from)? {
        let (recovery, term) = evidence::local_recovery(directory, query)?;
        (recovery, Some(term))
    } else {
        (crate::fabric_simulation::bounded_client::RecoverySource::Unavailable, None)
    };
    Ok((terminal, recovery, reopen_term))
}

pub(super) fn observed_horizon(
    directory: &std::path::Path,
    participant: &str,
    input: &crate::fabric_simulation::bounded_client::Input,
    reopen_term: Option<u64>,
    terminal_term: Option<u64>,
) -> crate::failures::Result<(u64, u64, Option<u64>, bool)> {
    let horizon_path = directory.join(format!("{participant}-client-horizon.preserves"));
    if !horizon_path.try_exists().map_err(crate::failures::Failure::from)? {
        return Ok((0, reopen_term.unwrap_or(0), None, false));
    }
    let value = read_value(&horizon_path)?;
    let fields = crate::codec::simple_record_fields(&value, "molten-client-native-horizon-v2", 8)?;
    if canonical::required_string(&fields[0], "horizon input")?
        != crate::fabric_simulation::bounded_client::input_ref(input)?
        || canonical::required_string(&fields[1], "horizon participant")? != participant
    {
        return Err(crate::failures::Failure::invalid_harness("participant horizon binding mismatch"));
    }
    let start_term = crate::fabric_simulation::bounded_client::unsigned_integer(&fields[2])?;
    let first_step = crate::fabric_simulation::bounded_client::unsigned_integer(&fields[3])?;
    let last_step = crate::fabric_simulation::bounded_client::unsigned_integer(&fields[4])?;
    let first_term = crate::fabric_simulation::bounded_client::unsigned_integer(&fields[5])?;
    let last_term = crate::fabric_simulation::bounded_client::unsigned_integer(&fields[6])?;
    let is_fault_off = canonical::required_bool(&fields[7], "fault off throughout interval")?;
    // A terminal election cannot retroactively stabilize an earlier interval.
    // The marker must cover the requested duration after advancement from the
    // independently observed reopen term, inside the admitted loop budget.
    let is_term_advanced = reopen_term == Some(start_term) && first_term > start_term && last_term >= first_term;
    let is_step_bounded =
        last_step.checked_sub(first_step) == Some(input.recovery_ticks) && last_step < input.max_event_loop_iterations;
    let is_terminal_consistent = terminal_term.is_none_or(|term| term >= last_term) && is_fault_off;
    if !is_term_advanced || !is_step_bounded || !is_terminal_consistent {
        return Err(crate::failures::Failure::invalid_harness("participant recovery interval is not stabilized"));
    }
    debug_assert!(last_term >= first_term);
    debug_assert!(is_fault_off);
    Ok((input.recovery_ticks, start_term, terminal_term.map(|_| last_term), is_fault_off))
}
