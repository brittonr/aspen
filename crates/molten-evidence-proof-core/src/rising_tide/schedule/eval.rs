//! Pure host-capability evaluation and generation-fenced schedule claiming.

/// Capability profile of a fleet host evaluating Aspen `fabric_time` schedules.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostCapabilityProfile {
    pub host: alloc::string::String,
    pub arch: alloc::string::String,
    pub verify_kvm: bool,
    pub dev_kvm_present: bool,
    pub lan_ip: Option<alloc::string::String>,
    pub generation_blake3: Option<alloc::string::String>,
}

/// Reason why a schedule was skipped on a host during `evaluate_due_schedules`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize
)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleSkipReason {
    VerifyKvmDisabled,
    DevKvmAbsent,
    ArchMismatch,
    NotYetDue,
    InvalidSchedule,
}

/// A schedule skipped during `evaluate_due_schedules`, with an honest reason.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SkippedSchedule {
    pub schedule_id: alloc::string::String,
    pub profile: alloc::string::String,
    pub reason: ScheduleSkipReason,
    pub detail: alloc::string::String,
}

/// Deterministic output of `evaluate_due_schedules`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ScheduleEvaluation {
    pub host: alloc::string::String,
    pub arch: alloc::string::String,
    pub now_unix_secs: u64,
    pub due: alloc::vec::Vec<crate::rising_tide::RisingTideSchedule>,
    pub skipped: alloc::vec::Vec<SkippedSchedule>,
}

/// Pure evaluation of Aspen `fabric_time` schedules against a host's capability profile.
///
/// Honestly skips `required_verify_kvm = true` schedules on hosts where `verify_kvm = false`
/// (or `/dev/kvm` is absent), enforces `required_arch`, and sorts results deterministically by
/// `schedule_id`.
pub fn evaluate_due_schedules(
    schedules: &[crate::rising_tide::RisingTideSchedule],
    host_caps: &HostCapabilityProfile,
    now_unix_secs: u64,
) -> ScheduleEvaluation {
    let mut due = alloc::vec::Vec::with_capacity(schedules.len());
    let mut skipped = alloc::vec::Vec::with_capacity(schedules.len());

    for schedule in schedules {
        match check_schedule_eligibility(schedule, host_caps, now_unix_secs) {
            Ok(()) => due.push(schedule.clone()),
            Err((reason, detail)) => skipped.push(SkippedSchedule {
                schedule_id: schedule.schedule_id.clone(),
                profile: schedule.profile.clone(),
                reason,
                detail,
            }),
        }
    }

    due.sort_by(|left, right| left.schedule_id.cmp(&right.schedule_id));
    skipped.sort_by(|left, right| left.schedule_id.cmp(&right.schedule_id));
    debug_assert_eq!(due.len().saturating_add(skipped.len()), schedules.len());
    debug_assert!(due.len() <= schedules.len());
    ScheduleEvaluation {
        host: host_caps.host.clone(),
        arch: host_caps.arch.clone(),
        now_unix_secs,
        due,
        skipped,
    }
}

/// Pure generation-fenced claim transition for a due schedule.
///
/// Bumps `generation_fence` by 1, advances `next_due_unix_secs` to `now_unix_secs + interval_secs`,
/// and records `last_claimed_by = Some(host_caps.host)`.
pub fn claim_schedule_window(
    schedule: &crate::rising_tide::RisingTideSchedule,
    host_caps: &HostCapabilityProfile,
    now_unix_secs: u64,
) -> Result<crate::rising_tide::RisingTideSchedule, crate::rising_tide::RisingTideError> {
    if let Err((reason, detail)) = check_schedule_eligibility(schedule, host_caps, now_unix_secs) {
        return match reason {
            ScheduleSkipReason::NotYetDue => Err(crate::rising_tide::RisingTideError::ScheduleNotDue {
                schedule_id: schedule.schedule_id.clone(),
                next_due_unix_secs: schedule.next_due_unix_secs,
                now_unix_secs,
            }),
            ScheduleSkipReason::InvalidSchedule => Err(crate::rising_tide::RisingTideError::InvalidSchedule(detail)),
            other => Err(crate::rising_tide::RisingTideError::ScheduleNotEligible {
                schedule_id: schedule.schedule_id.clone(),
                reason: other,
            }),
        };
    }

    let next_fence = schedule.generation_fence.checked_add(1).ok_or_else(|| {
        crate::rising_tide::RisingTideError::GenerationFenceOverflow {
            schedule_id: schedule.schedule_id.clone(),
        }
    })?;
    let mut claimed = schedule.clone();
    claimed.generation_fence = next_fence;
    claimed.next_due_unix_secs = now_unix_secs.saturating_add(schedule.interval_secs);
    claimed.last_claimed_by = Some(host_caps.host.clone());
    debug_assert!(claimed.generation_fence > schedule.generation_fence);
    debug_assert_eq!(claimed.last_claimed_by.as_deref(), Some(host_caps.host.as_str()));
    Ok(claimed)
}

pub(super) fn check_schedule_eligibility(
    schedule: &crate::rising_tide::RisingTideSchedule,
    host_caps: &HostCapabilityProfile,
    now_unix_secs: u64,
) -> Result<(), (ScheduleSkipReason, alloc::string::String)> {
    if let Err(error) = schedule.validate() {
        return Err((ScheduleSkipReason::InvalidSchedule, alloc::format!("{error}")));
    }
    if host_caps.host.trim().is_empty() || host_caps.arch.trim().is_empty() {
        return Err((
            ScheduleSkipReason::InvalidSchedule,
            alloc::string::String::from("host capability profile requires non-empty host and arch"),
        ));
    }
    if schedule.required_verify_kvm {
        if !host_caps.verify_kvm {
            return Err((
                ScheduleSkipReason::VerifyKvmDisabled,
                alloc::format!(
                    "host `{}` has verify_kvm=false; cannot claim KVM schedule `{}`",
                    host_caps.host,
                    schedule.schedule_id
                ),
            ));
        }
        if !host_caps.dev_kvm_present {
            return Err((
                ScheduleSkipReason::DevKvmAbsent,
                alloc::format!(
                    "host `{}` lacks /dev/kvm; cannot claim KVM schedule `{}`",
                    host_caps.host,
                    schedule.schedule_id
                ),
            ));
        }
    }
    if let Some(required_arch) = schedule.required_arch.as_deref()
        && required_arch != host_caps.arch
    {
        return Err((
            ScheduleSkipReason::ArchMismatch,
            alloc::format!(
                "schedule `{}` requires arch `{required_arch}`, host `{}` is `{}`",
                schedule.schedule_id,
                host_caps.host,
                host_caps.arch
            ),
        ));
    }
    if now_unix_secs < schedule.next_due_unix_secs {
        return Err((
            ScheduleSkipReason::NotYetDue,
            alloc::format!(
                "schedule `{}` next due at {}, now={now_unix_secs}",
                schedule.schedule_id,
                schedule.next_due_unix_secs
            ),
        ));
    }
    debug_assert!(now_unix_secs >= schedule.next_due_unix_secs);
    debug_assert!(!host_caps.host.trim().is_empty());
    Ok(())
}
