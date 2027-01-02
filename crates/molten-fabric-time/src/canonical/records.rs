mod types;
mod vocab;

pub use self::types::*;
pub use self::vocab::*;
use super::*;

pub(super) const FABRIC_TIME_PROFILE_RECORD: &str = "fabric-time-profile-v1";
pub(super) const FABRIC_TIME_EVENT_RECORD: &str = "fabric-time-event-v1";
pub(super) const FABRIC_SCHEDULER_EVENT_RECORD: &str = "fabric-time-event-v2";
pub(super) const FABRIC_RUNNABLE_RECORD: &str = "fabric-time-runnable-v2";
pub(super) const FABRIC_TIME_RUN_RECORD: &str = "fabric-time-run-v1";
pub(super) const MAX_RUN_EVIDENCE_REFS: usize = 4_096;

// r[impl molten.modularity.fabric_boundary.compatibility]
// r[impl molten.fabric_time.evidence]
pub fn admit_profile(descriptor: &super::TimeProfileDescriptor) -> molten_node_host::error::Result<Profile> {
    let profile =
        super::admit_time_profile(descriptor).map_err(|issues| validation_error("fabric time profile", &issues))?;
    let value = profile_value(&profile);
    let profile_ref = molten_preserves_shell::canonical_hash(&value)?;
    Ok(Profile {
        profile,
        profile_ref,
        value,
    })
}

// r[impl molten.fabric_time.time_domains]
pub fn value(profile: &Profile, time: &super::TimeValue) -> molten_node_host::error::Result<Value> {
    super::validate_time_value(&profile.profile, time)
        .map_err(|error| validation_error("canonical time value", &[error]))?;
    let mut details = vec![
        field("profile-admission-ref", molten_preserves_shell::string(&profile.profile_ref)),
        field("profile-contract-ref", molten_preserves_shell::string(time.profile_ref())),
        field("domain", molten_preserves_shell::string(time.domain().as_str())),
        field("ticks", molten_preserves_shell::u64_value(time.ticks())),
    ];
    if let super::TimeValue::Wall(wall) = time {
        details.push(field("uncertainty-nanos", molten_preserves_shell::u64_value(wall.uncertainty_nanos)));
        details.push(field("observation-sequence", molten_preserves_shell::u64_value(wall.observation_sequence)));
    }
    details.push(checks(&["domain-explicit", "profile-bound", "checked-range"]));
    let value = molten_preserves_shell::record("fabric-time-value-v1", details);
    let value_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!value_ref.is_empty());
    debug_assert_eq!(time.profile_ref(), profile.profile.profile_ref);
    Ok(Value {
        time: time.clone(),
        value_ref,
        value,
    })
}

pub fn duration(profile: &Profile, duration: &super::CheckedDuration) -> molten_node_host::error::Result<Duration> {
    super::validate_duration(&profile.profile, duration)
        .map_err(|error| validation_error("canonical duration", &[error]))?;
    let value = molten_preserves_shell::record("fabric-time-duration-v1", vec![
        field("profile-admission-ref", molten_preserves_shell::string(&profile.profile_ref)),
        field("profile-contract-ref", molten_preserves_shell::string(&duration.profile_ref)),
        field("domain", molten_preserves_shell::string(duration.domain.as_str())),
        field("ticks", molten_preserves_shell::u64_value(duration.ticks)),
        checks(&["domain-explicit", "profile-bound", "checked-range"]),
    ]);
    let value_ref = molten_preserves_shell::canonical_hash(&value)?;
    Ok(Duration {
        duration: duration.clone(),
        value_ref,
        value,
    })
}

// r[impl molten.fabric_time.live_sim_parity]
pub fn port_descriptors(profile: &Profile) -> Vec<molten_transport_fabric::fabric::FabricPortDescriptor> {
    let (determinism, replay) = replay_classes(profile.profile.kind);
    debug_assert!(!profile.profile.profile_id.is_empty());
    debug_assert!(!profile.profile_ref.is_empty());
    vec![
        port_descriptor(PortDescriptorInput {
            port_id: FABRIC_CLOCK_PORT_ID,
            class: molten_transport_fabric::fabric::FabricPortClass::Time,
            operations: &[
                "observe-wall",
                "observe-monotonic",
                "advance-logical",
                "advance-virtual",
                "convert-explicit",
            ],
            input_schemas: &[super::FABRIC_TIME_PROFILE_SCHEMA],
            output_schemas: &[super::FABRIC_TIME_OBSERVATION_SCHEMA],
            authorities: &[molten_transport_fabric::fabric::FabricAuthority::Time],
            resources: &[molten_transport_fabric::fabric::FabricResource::LogicalTime],
            determinism,
            replay,
            profile,
        }),
        port_descriptor(PortDescriptorInput {
            port_id: FABRIC_TIMER_PORT_ID,
            class: molten_transport_fabric::fabric::FabricPortClass::Time,
            operations: &["schedule", "poll", "cancel", "cleanup-generation"],
            input_schemas: &[super::FABRIC_TIME_PROFILE_SCHEMA],
            output_schemas: &[super::FABRIC_TIMER_EVENT_SCHEMA],
            authorities: &[molten_transport_fabric::fabric::FabricAuthority::Time],
            resources: &[
                molten_transport_fabric::fabric::FabricResource::LogicalTime,
                molten_transport_fabric::fabric::FabricResource::QueueDepth,
            ],
            determinism,
            replay,
            profile,
        }),
        port_descriptor(PortDescriptorInput {
            port_id: FABRIC_SCHEDULER_PORT_ID,
            class: molten_transport_fabric::fabric::FabricPortClass::Scheduling,
            operations: &["wake", "choose", "yield", "block", "cancel", "cleanup-generation"],
            input_schemas: &[super::FABRIC_TIME_PROFILE_SCHEMA, FABRIC_RUNNABLE_SCHEMA],
            output_schemas: &[super::FABRIC_SCHEDULER_EVENT_SCHEMA],
            authorities: &[molten_transport_fabric::fabric::FabricAuthority::Scheduling],
            resources: &[
                molten_transport_fabric::fabric::FabricResource::Concurrency,
                molten_transport_fabric::fabric::FabricResource::QueueDepth,
            ],
            determinism,
            replay,
            profile,
        }),
        port_descriptor(PortDescriptorInput {
            port_id: FABRIC_ENTROPY_PORT_ID,
            class: molten_transport_fabric::fabric::FabricPortClass::Time,
            operations: &["open-purpose-stream", "draw-bytes", "draw-choice"],
            input_schemas: &[super::FABRIC_TIME_PROFILE_SCHEMA],
            output_schemas: &[super::FABRIC_ENTROPY_EVENT_SCHEMA],
            authorities: &[molten_transport_fabric::fabric::FabricAuthority::Time],
            resources: &[molten_transport_fabric::fabric::FabricResource::Memory],
            determinism,
            replay,
            profile,
        }),
    ]
}

pub(super) fn replay_classes(
    kind: super::TimeProfileKind,
) -> (molten_transport_fabric::fabric::DeterminismClass, molten_transport_fabric::fabric::ReplayClass) {
    match kind {
        super::TimeProfileKind::Live => (
            molten_transport_fabric::fabric::DeterminismClass::ExternalEffect,
            molten_transport_fabric::fabric::ReplayClass::RecordedEffectRequired,
        ),
        super::TimeProfileKind::DeterministicSimulation => (
            molten_transport_fabric::fabric::DeterminismClass::DeterministicWithRecordedInputs,
            molten_transport_fabric::fabric::ReplayClass::Recompute,
        ),
    }
}

// r[impl molten.fabric_time.timers]
pub fn timer_event(profile_ref: &str, transition: &super::TimerTransition) -> molten_node_host::error::Result<Event> {
    event(
        EventHeader {
            profile_ref,
            kind: EventKind::Timer,
            generation: transition.next.key.generation,
            subject: &transition.next.key.service_id,
            action: timer_action(transition.action),
            ticks: transition.next.next_deadline_ticks,
        },
        vec![
            field("timer-sequence", molten_preserves_shell::u64_value(transition.next.key.sequence)),
            field("delivery-count", molten_preserves_shell::u64_value(transition.delivery_count)),
            field("skipped-count", molten_preserves_shell::u64_value(transition.skipped_count)),
            field("lateness-ticks", molten_preserves_shell::u64_value(transition.lateness_ticks)),
            field("fire-count", molten_preserves_shell::u64_value(transition.next.fire_count)),
            field("timer-slot-charge", molten_preserves_shell::u64_value(transition.next.resource_charge.timer_slots)),
            field(
                "delivery-queue-unit-charge",
                molten_preserves_shell::u64_value(transition.next.resource_charge.delivery_queue_units),
            ),
        ],
        &["generation-fenced", "duplicate-fire-checked", "resource-accounted"],
    )
}

pub(super) fn timer_action(action: super::TimerAction) -> &'static str {
    match action {
        super::TimerAction::NotDue => "not-due",
        super::TimerAction::Deliver => "deliver",
        super::TimerAction::Coalesced => "coalesced",
        super::TimerAction::DroppedLate => "dropped-late",
        super::TimerAction::DroppedOverload => "dropped-overload",
        super::TimerAction::Backpressure => "backpressure",
        super::TimerAction::RetainedOverload => "retained-overload",
        super::TimerAction::Cancelled => "cancelled",
        super::TimerAction::DiscardedStaleGeneration => "discarded-stale-generation",
    }
}

pub(super) fn scheduler_action(action: super::SchedulerAction) -> &'static str {
    match action {
        super::SchedulerAction::Woken => "woken",
        super::SchedulerAction::Yielded => "yielded",
        super::SchedulerAction::Blocked => "blocked",
        super::SchedulerAction::Completed => "completed",
        super::SchedulerAction::Cancelled => "cancelled",
        super::SchedulerAction::RejectedOverload => "rejected-overload",
        super::SchedulerAction::Backpressure => "backpressure",
        super::SchedulerAction::DiscardedStaleGeneration => "discarded-stale-generation",
    }
}

pub(super) fn deadline_status(status: super::DeadlineStatus) -> &'static str {
    match status {
        super::DeadlineStatus::Pending => "pending",
        super::DeadlineStatus::Expired => "expired",
        super::DeadlineStatus::IndeterminateWithinUncertainty => "indeterminate-within-uncertainty",
    }
}

pub(super) fn lease_decision(decision: super::LeaseDecisionKind) -> &'static str {
    match decision {
        super::LeaseDecisionKind::LocallyActive => "locally-active",
        super::LeaseDecisionKind::LocallyExpired => "locally-expired",
        super::LeaseDecisionKind::IndeterminateWithinUncertainty => "indeterminate-within-uncertainty",
        super::LeaseDecisionKind::RenewalAllowed => "renewal-allowed",
        super::LeaseDecisionKind::ExclusiveActionAllowed => "exclusive-action-allowed",
        super::LeaseDecisionKind::DeniedWithoutFencing => "denied-without-fencing",
        super::LeaseDecisionKind::DeniedStaleFencingToken => "denied-stale-fencing-token",
        super::LeaseDecisionKind::DeniedExpired => "denied-expired",
    }
}

pub(super) fn clock_anomaly(kind: super::WallClockAnomalyKind) -> &'static str {
    match kind {
        super::WallClockAnomalyKind::Stable => "stable",
        super::WallClockAnomalyKind::BackwardJump => "backward-jump",
        super::WallClockAnomalyKind::ForwardJump => "forward-jump",
        super::WallClockAnomalyKind::ExcessiveUncertainty => "excessive-uncertainty",
    }
}

pub(super) fn record_string_field(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<String> {
    let field_value = named_field_value(value, label)?;
    required_string(&field_value, label)
}

pub(super) fn record_u64_field(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<u64> {
    let field_value = named_field_value(value, label)?;
    field_value
        .as_u64()
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected u64 for {label}")))?
        .map_err(|error| {
            molten_node_host::error::Failure::invalid_harness(format!("u64 out of range for {label}: {error}"))
        })
}
