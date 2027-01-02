use super::*;

// r[impl molten.audit_f11.freshness]
pub fn runnable_key_value(key: &super::RunnableKey) -> molten_node_host::error::Result<preserves::IOValue> {
    super::validate_runnable_key(key).map_err(|error| validation_error("runnable occurrence", &[error]))?;
    Ok(molten_preserves_shell::record(FABRIC_RUNNABLE_RECORD, vec![
        field("service-id", molten_preserves_shell::string(&key.service_id)),
        field("generation", molten_preserves_shell::u64_value(key.generation)),
        field("runnable-id", molten_preserves_shell::string(&key.runnable_id)),
        field("occurrence-sequence", molten_preserves_shell::u64_value(key.occurrence_sequence)),
    ]))
}

/// Decode only the occurrence-fenced cohort. Legacy names never imply fresh issuance.
// r[impl molten.audit_f11.freshness]
pub fn parse_runnable_key(value: &preserves::IOValue) -> molten_node_host::error::Result<super::RunnableKey> {
    const FIELD_COUNT: usize = 4;
    const RUNNABLE_INDEX: usize = 2;
    const OCCURRENCE_INDEX: usize = 3;
    let fields = value.collect_simple_record(FABRIC_RUNNABLE_RECORD, Some(FIELD_COUNT)).ok_or_else(|| {
        molten_node_host::error::Failure::invalid_harness("expected occurrence-fenced runnable v2 with four fields")
    })?;
    let key = super::RunnableKey {
        service_id: record_string_field(&fields[0], "service-id")?,
        generation: record_u64_field(&fields[1], "generation")?,
        runnable_id: record_string_field(&fields[RUNNABLE_INDEX], "runnable-id")?,
        occurrence_sequence: record_u64_field(&fields[OCCURRENCE_INDEX], "occurrence-sequence")?,
    };
    super::validate_runnable_key(&key).map_err(|error| validation_error("runnable occurrence", &[error]))?;
    Ok(key)
}

pub(super) fn scheduler_state_value(
    state: &super::SchedulerState,
) -> molten_node_host::error::Result<preserves::IOValue> {
    let slots = state
        .runnables
        .iter()
        .map(|slot| {
            let Some(runnable) = slot else {
                return Ok(molten_preserves_shell::record("vacant-runnable-v2", Vec::new()));
            };
            let phase = match runnable.phase {
                super::RunnablePhase::Ready => "ready",
                super::RunnablePhase::Running => "running",
                super::RunnablePhase::Blocked => "blocked",
                super::RunnablePhase::Completed => "completed",
                super::RunnablePhase::Cancelled => "cancelled",
            };
            Ok(molten_preserves_shell::record("occupied-runnable-v2", vec![
                field("occurrence", runnable_key_value(&runnable.key)?),
                field("priority", preserves::IOValue::new(i64::from(runnable.priority))),
                field("enqueue-sequence", molten_preserves_shell::u64_value(runnable.enqueue_sequence)),
                field("wait-turns", molten_preserves_shell::u64_value(runnable.wait_turns)),
                field("phase", molten_preserves_shell::string(phase)),
                field("terminal-sequence", optional_u64(runnable.terminal_sequence)),
            ]))
        })
        .collect::<molten_node_host::error::Result<Vec<_>>>()?;
    debug_assert_eq!(slots.len(), state.runnables.len());
    debug_assert!(!state.profile_ref.is_empty());
    Ok(molten_preserves_shell::record("fabric-time-scheduler-state-v2", vec![
        field("profile-contract-ref", molten_preserves_shell::string(&state.profile_ref)),
        field("generation", molten_preserves_shell::u64_value(state.generation)),
        field("terminal-retention-limit", molten_preserves_shell::u64_value(state.terminal_retention_cap)),
        field("highest-occurrence-sequence", molten_preserves_shell::u64_value(state.highest_occurrence_sequence)),
        field("next-enqueue-sequence", molten_preserves_shell::u64_value(state.next_enqueue_sequence)),
        field("choice-sequence", molten_preserves_shell::u64_value(state.choice_sequence)),
        field("next-terminal-sequence", molten_preserves_shell::u64_value(state.next_terminal_sequence)),
        field("slots", molten_preserves_shell::sequence(slots)),
    ]))
}
