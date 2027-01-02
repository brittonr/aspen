//! Fault-stage and recovery admission for external live reliability evidence.

pub(super) fn validate_faults(
    expected: &super::Expected,
    evidence: &super::Observed,
    events: &[serde_json::Value],
) -> Result<(), super::Issue> {
    let profile = &expected.fault.profile;
    crate::live_reliability::fault::admit(profile, &expected.endpoints).map_err(|_| super::Issue::Fault)?;
    crate::live_reliability::fault::admit_plan(&profile.fault, &expected.plan).map_err(|_| super::Issue::Fault)?;
    let fault_events = events.iter().filter(|event| event["kind"] == "fault").count();
    let (mechanism, duration_ms) = match &profile.fault {
        crate::live_reliability::fault::Mechanism::NoFault => {
            return if expected.fault.effect_ref.is_none() && evidence.faults.is_empty() && fault_events == 0 {
                Ok(())
            } else {
                Err(super::Issue::Fault)
            };
        }
        crate::live_reliability::fault::Mechanism::ProcessRestart { down_ms, .. } => ("process-restart", *down_ms),
        crate::live_reliability::fault::Mechanism::TemporaryPartition { duration_ms, .. } => {
            ("temporary-partition", *duration_ms)
        }
        crate::live_reliability::fault::Mechanism::MajorityStop { down_ms, .. } => ("majority-stop", *down_ms),
        crate::live_reliability::fault::Mechanism::VmReboot { down_ms, .. } => ("vm-reboot", *down_ms),
        crate::live_reliability::fault::Mechanism::VmPowerLoss { down_ms, .. } => ("vm-power-loss", *down_ms),
        crate::live_reliability::fault::Mechanism::DiskLoss { down_ms, .. } => ("disk-loss", *down_ms),
    };
    let [fault] = evidence.faults.as_slice() else {
        return Err(super::Issue::Fault);
    };
    let is_count_or_mech_bad = fault_events != 3 || fault.mechanism != mechanism;
    let is_effect_ref_bad = expected.fault.effect_ref.as_deref() != Some(fault.effect_ref.as_str())
        || !crate::live_reliability::checker::reference(&fault.effect_ref);
    if is_count_or_mech_bad || is_effect_ref_bad {
        return Err(super::Issue::Fault);
    }
    validate_fault_stages(fault, events)?;
    let disruption = interval_ns(events, (fault.applied, fault.healed)).ok_or(super::Issue::Fault)?;
    let recovery = interval_ns(events, (fault.healed, fault.recovered)).ok_or(super::Issue::Fault)?;
    if !(duration_ms.saturating_mul(NS_PER_MS)..=profile.heal_deadline_ms.saturating_mul(NS_PER_MS))
        .contains(&disruption)
        || recovery > profile.recovery_deadline_ms.saturating_mul(NS_PER_MS)
    {
        return Err(super::Issue::Fault);
    }
    if matches!(profile.fault, crate::live_reliability::fault::Mechanism::MajorityStop { .. }) {
        validate_quorum_loss(fault, events)?;
    }
    if matches!(profile.fault, crate::live_reliability::fault::Mechanism::DiskLoss { .. }) {
        validate_disk_loss_record(fault)?;
    }
    debug_assert_eq!(fault_events, 3);
    debug_assert_eq!(fault.mechanism, mechanism);
    Ok(())
}

/// A disk loss is judged by its record, never by its label: the observation must carry the exact
/// record its `effect_ref` names, and that record must show the namespace deleted and the rebuild.
// r[impl molten.testing.live_disk_loss_evidence]
fn validate_disk_loss_record(fault: &super::FaultObservation) -> Result<(), super::Issue> {
    let record = fault.effect_record.as_deref().ok_or(super::Issue::Fault)?;
    let digest = format!("blake3:{}", blake3::hash(record.as_bytes()).to_hex());
    let is_record = crate::live_reliability::intake::is_disk_loss_record(record.as_bytes(), &fault.id);
    if digest != fault.effect_ref || !is_record {
        return Err(super::Issue::Fault);
    }
    Ok(())
}

/// A stopped majority leaves no quorum: some write invoked after the stop applied must complete
/// before heal, and none of those writes may be acknowledged. Writes still pending or completing
/// after heal say nothing about the loss window.
fn validate_quorum_loss(fault: &super::FaultObservation, events: &[serde_json::Value]) -> Result<(), super::Issue> {
    let window = fault.applied.saturating_add(1)..fault.healed;
    let in_window = |index: &u64| window.contains(index);
    let completions: Vec<&serde_json::Value> = (0_u64..)
        .zip(events)
        .filter(|(index, event)| in_window(index) && event["kind"] == "invoke" && event["input"]["function"] == "write")
        .filter_map(|(_, invoke)| {
            (0_u64..)
                .zip(events)
                .find(|(index, event)| {
                    in_window(index) && event["kind"] == "complete" && event["attempt_id"] == invoke["attempt_id"]
                })
                .map(|(_, complete)| complete)
        })
        .collect();
    if completions.is_empty() || completions.iter().any(|complete| complete["outcome"] == "ok") {
        return Err(super::Issue::Fault);
    }
    debug_assert!(!completions.is_empty());
    debug_assert!(fault.applied < fault.healed);
    Ok(())
}

fn validate_fault_stages(fault: &super::FaultObservation, events: &[serde_json::Value]) -> Result<(), super::Issue> {
    if !(fault.selected < fault.applied
        && fault.applied < fault.observed
        && fault.observed < fault.healed
        && fault.healed < fault.recovered)
    {
        return Err(super::Issue::Fault);
    }
    for (phase, index) in [
        ("selected", fault.selected),
        ("applied", fault.applied),
        ("observed", fault.observed),
    ] {
        let event = event_at(events, index).ok_or(super::Issue::Fault)?;
        let is_stage_mismatch = event["kind"] != "fault" || event["phase"] != phase;
        let is_id_or_ref_mismatch = event["fault_attempt_id"] != fault.id
            || (phase != "selected" && event["effect_record_ref"] != fault.effect_ref);
        if is_stage_mismatch || is_id_or_ref_mismatch {
            return Err(super::Issue::Fault);
        }
    }
    for (phase, index) in [("heal", fault.healed), ("recovery", fault.recovered)] {
        let event = event_at(events, index).ok_or(super::Issue::Fault)?;
        if event["kind"] != "lifecycle" || event["phase"] != phase {
            return Err(super::Issue::Fault);
        }
    }
    debug_assert!(fault.selected < fault.recovered);
    debug_assert!(!fault.id.is_empty());
    Ok(())
}

const NS_PER_MS: u64 = 1_000_000;

fn interval_ns(events: &[serde_json::Value], (start, end): (u64, u64)) -> Option<u64> {
    elapsed_ns(event_at(events, start)?, event_at(events, end)?)
}

fn elapsed_ns(start: &serde_json::Value, end: &serde_json::Value) -> Option<u64> {
    end["controller_time_ns"].as_u64()?.checked_sub(start["controller_time_ns"].as_u64()?)
}

pub(super) fn validate_recovery(
    expected: &super::Expected,
    evidence: &super::Observed,
    events: &[serde_json::Value],
) -> Result<(), super::Issue> {
    let mut endpoints = std::collections::BTreeSet::new();
    let mut attempts = std::collections::BTreeSet::new();
    let last_recovery = evidence.faults.iter().map(|f| f.recovered).max();
    for read in &evidence.recovery {
        let is_duplicate = !endpoints.insert(read.endpoint.clone()) || !attempts.insert(&read.attempt_id);
        let is_unready = !read.ready || !read.stable_membership || read.elapsed_ms > expected.max_recovery_ms;
        if is_duplicate || is_unready {
            return Err(super::Issue::Recovery);
        }
        validate_final_read(expected, events, last_recovery, read)?;
    }
    if endpoints != expected.endpoints {
        return Err(super::Issue::Recovery);
    }
    if evidence.report["verdict"] == "valid" && evidence.recovery.windows(2).any(|r| r[0].value != r[1].value) {
        return Err(super::Issue::Recovery);
    }
    debug_assert_eq!(endpoints.len(), expected.endpoints.len());
    debug_assert_eq!(attempts.len(), evidence.recovery.len());
    Ok(())
}

/// One endpoint's final read must follow fresh readiness and stable membership after the last
/// recovery.
fn validate_final_read(
    expected: &super::Expected,
    events: &[serde_json::Value],
    last_recovery: Option<u64>,
    read: &super::FinalRead,
) -> Result<(), super::Issue> {
    let invoke = events
        .iter()
        .find(|e| e["kind"] == "invoke" && e["attempt_id"] == read.attempt_id)
        .ok_or(super::Issue::Recovery)?;
    let complete = events
        .iter()
        .find(|e| e["kind"] == "complete" && e["attempt_id"] == read.attempt_id)
        .ok_or(super::Issue::Recovery)?;
    let final_start = expected.plan.operations.len().saturating_sub(expected.endpoints.len());
    let operation = expected.plan.operations[final_start..]
        .iter()
        .find(|op| invoke["logical_operation_id"] == op.id)
        .ok_or(super::Issue::Recovery)?;
    let ready = event_at(events, read.ready_event).ok_or(super::Issue::Recovery)?;
    let membership = event_at(events, read.stable_membership_event).ok_or(super::Issue::Recovery)?;
    let invocation = invoke["event_index"].as_u64().ok_or(super::Issue::Recovery)?;
    let check = FinalReadCheck {
        expected,
        ready,
        membership,
        invoke,
        complete,
        operation_endpoint: &operation.endpoint,
        last_recovery,
        read,
    };
    if !read_lifecycle_events_valid(&check, invocation) {
        return Err(super::Issue::Recovery);
    }
    let fault_policy = &expected.fault.profile;
    let mut samples = stable_membership_observations(events, read.stable_membership_event, last_recovery);
    let first_sample = samples.next().ok_or(super::Issue::Recovery)?;
    if (samples.count() as u64).saturating_add(1) < u64::from(read.stable_membership_observations)
        || elapsed_ns(first_sample, membership)
            .is_none_or(|span| span < fault_policy.stable_membership_ms.saturating_mul(NS_PER_MS))
    {
        return Err(super::Issue::Recovery);
    }
    debug_assert!(read.ready_event < invocation);
    debug_assert!(read.stable_membership_event < invocation);
    validate_final_read_result(&check)
}

struct FinalReadCheck<'a> {
    expected: &'a super::Expected,
    ready: &'a serde_json::Value,
    membership: &'a serde_json::Value,
    invoke: &'a serde_json::Value,
    complete: &'a serde_json::Value,
    operation_endpoint: &'a str,
    last_recovery: Option<u64>,
    read: &'a super::FinalRead,
}

fn read_lifecycle_events_valid(check: &FinalReadCheck<'_>, invocation: u64) -> bool {
    let is_lifecycle_kind = check.ready["kind"] == "lifecycle"
        && check.ready["phase"] == "ready"
        && check.membership["kind"] == "lifecycle"
        && check.membership["phase"] == "stable-membership";
    let is_before_invoke = check.read.ready_event < invocation && check.read.stable_membership_event < invocation;
    let has_observations = check.read.stable_membership_observations
        >= check.expected.admitted.profile().recovery.stable_membership_observations;
    let is_after_recovery = check
        .last_recovery
        .is_none_or(|i| check.read.ready_event > i && check.read.stable_membership_event > i);
    is_lifecycle_kind && is_before_invoke && has_observations && is_after_recovery
}

fn validate_final_read_result(check: &FinalReadCheck<'_>) -> Result<(), super::Issue> {
    let fault_policy = &check.expected.fault.profile;
    let elapsed = elapsed_ns(check.ready, check.complete).ok_or(super::Issue::Recovery)?;
    let final_read_start = if check.read.ready_event > check.read.stable_membership_event {
        check.ready
    } else {
        check.membership
    };
    let is_elapsed_mismatch = elapsed / NS_PER_MS != check.read.elapsed_ms
        || elapsed > check.expected.max_recovery_ms.saturating_mul(NS_PER_MS);
    let is_deadline_exceeded = elapsed
        > check.expected.admitted.profile().recovery.timeout_ms.saturating_mul(NS_PER_MS)
        || elapsed_ns(final_read_start, check.complete)
            .is_none_or(|span| span > fault_policy.final_read_deadline_ms.saturating_mul(NS_PER_MS));
    if is_elapsed_mismatch || is_deadline_exceeded {
        return Err(super::Issue::Recovery);
    }
    let is_op_mismatch = check.invoke["input"]["function"] != "read" || check.operation_endpoint != check.read.endpoint;
    let is_outcome_mismatch = check.complete["outcome"] != "ok"
        || check.complete["output"] != check.read.value
        || check
            .last_recovery
            .is_some_and(|index| check.invoke["event_index"].as_u64().is_none_or(|i| i <= index));
    if is_op_mismatch || is_outcome_mismatch {
        return Err(super::Issue::Recovery);
    }
    debug_assert_eq!(check.operation_endpoint, check.read.endpoint);
    debug_assert_eq!(elapsed / NS_PER_MS, check.read.elapsed_ms);
    Ok(())
}

/// Stable-membership samples in the fresh observation interval, not proof of continuity.
fn stable_membership_observations(
    events: &[serde_json::Value],
    through: u64,
    last_recovery: Option<u64>,
) -> impl Iterator<Item = &serde_json::Value> {
    events
        .iter()
        .zip(0_u64..)
        .take_while(move |(_, index)| *index <= through)
        .filter(move |(event, index)| {
            event["kind"] == "lifecycle"
                && event["phase"] == "stable-membership"
                && last_recovery.is_none_or(|recovery| *index > recovery)
        })
        .map(|(event, _)| event)
}

/// Event lookup by producer-recorded index; indices beyond the platform address space are absent.
fn event_at(events: &[serde_json::Value], index: u64) -> Option<&serde_json::Value> {
    usize::try_from(index).ok().and_then(|index| events.get(index))
}
