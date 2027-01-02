//! The runtime source catalog: every existing nondeterminism path, bound to a
//! declared replay source.
//!
//! Hostcalls come from `RuntimeHostcall`, effect ports from `EffectKind`,
//! asynchronous deliveries from `SchedulerChoiceKind`, scheduler decisions from
//! the scheduler replay policy, and the clock and entropy stream from the
//! virtual time profile. Each classification is an exhaustive match, so a new
//! variant cannot reach replay without a handling decision.

use molten_core::world_replay::*;

pub const CLOCK_VIRTUAL_TIME_SOURCE: &str = "clock:virtual-time";
pub const ENTROPY_SEEDED_STREAM_SOURCE: &str = "entropy:seeded-stream";
pub const SCHEDULER_DECISION_SOURCE: &str = "scheduler:decision";

const RUNTIME_HOSTCALLS: [molten_engine_shell::RuntimeHostcall; 4] = [
    molten_engine_shell::RuntimeHostcall::Send,
    molten_engine_shell::RuntimeHostcall::Subscribe,
    molten_engine_shell::RuntimeHostcall::BlobGet,
    molten_engine_shell::RuntimeHostcall::BlobPut,
];
const EFFECT_KINDS: [molten_core::planning::EffectKind; 7] = [
    molten_core::planning::EffectKind::StoreWrite,
    molten_core::planning::EffectKind::StoreDelete,
    molten_core::planning::EffectKind::TransportSend,
    molten_core::planning::EffectKind::ExecuteWorker,
    molten_core::planning::EffectKind::ClockRead,
    molten_core::planning::EffectKind::ReceiptWrite,
    molten_core::planning::EffectKind::RegistryRead,
];
const ASYNC_CHOICES: [molten_core::fabric_simulation::SchedulerChoiceKind; 6] = [
    molten_core::fabric_simulation::SchedulerChoiceKind::Runnable,
    molten_core::fabric_simulation::SchedulerChoiceKind::MessageDelivery,
    molten_core::fabric_simulation::SchedulerChoiceKind::TimerFire,
    molten_core::fabric_simulation::SchedulerChoiceKind::StorageCompletion,
    molten_core::fabric_simulation::SchedulerChoiceKind::ProcessLifecycle,
    molten_core::fabric_simulation::SchedulerChoiceKind::FaultActivation,
];

const fn source(
    kind: PlaybackSourceKind,
    handling: PlaybackSourceHandling,
    is_external_mutation: bool,
) -> (PlaybackSourceKind, PlaybackSourceHandling, bool) {
    (kind, handling, is_external_mutation)
}

/// The source of a runtime hostcall: its capability name.
pub fn hostcall_source(hostcall: molten_engine_shell::RuntimeHostcall) -> PlaybackSource {
    let (kind, handling, is_external_mutation) = match hostcall {
        molten_engine_shell::RuntimeHostcall::Send
        | molten_engine_shell::RuntimeHostcall::Subscribe
        | molten_engine_shell::RuntimeHostcall::BlobPut => {
            source(PlaybackSourceKind::Hostcall, PlaybackSourceHandling::RecordedObservation, true)
        }
        molten_engine_shell::RuntimeHostcall::BlobGet => {
            source(PlaybackSourceKind::Hostcall, PlaybackSourceHandling::RecordedObservation, false)
        }
    };
    row(hostcall.capability_name(), kind, handling, is_external_mutation)
}

/// The source of a typed effect port.
pub fn effect_source(effect: molten_core::planning::EffectKind) -> PlaybackSource {
    let (identifier, (kind, handling, is_external_mutation)) = match effect {
        molten_core::planning::EffectKind::StoreWrite => (
            "effect:store-write",
            source(PlaybackSourceKind::EffectPort, PlaybackSourceHandling::RecordedObservation, true),
        ),
        molten_core::planning::EffectKind::StoreDelete => (
            "effect:store-delete",
            source(PlaybackSourceKind::EffectPort, PlaybackSourceHandling::RecordedObservation, true),
        ),
        molten_core::planning::EffectKind::TransportSend => (
            "effect:transport-send",
            source(PlaybackSourceKind::EffectPort, PlaybackSourceHandling::RecordedObservation, true),
        ),
        molten_core::planning::EffectKind::ExecuteWorker => (
            "effect:execute-worker",
            source(PlaybackSourceKind::EffectPort, PlaybackSourceHandling::RecordedObservation, true),
        ),
        molten_core::planning::EffectKind::ClockRead => {
            ("effect:clock-read", source(PlaybackSourceKind::Clock, PlaybackSourceHandling::Simulated, false))
        }
        molten_core::planning::EffectKind::ReceiptWrite => (
            "effect:receipt-write",
            source(PlaybackSourceKind::EffectPort, PlaybackSourceHandling::RecordedObservation, true),
        ),
        molten_core::planning::EffectKind::RegistryRead => (
            "effect:registry-read",
            source(PlaybackSourceKind::ExternalRead, PlaybackSourceHandling::RecordedObservation, false),
        ),
    };
    let source = row(identifier, kind, handling, is_external_mutation);
    debug_assert!(source.source_id.starts_with("effect:"));
    debug_assert!(!source.is_sensitive);
    source
}

/// The source of one asynchronous delivery or scheduler choice kind.
pub fn async_source(
    choice: molten_core::fabric_simulation::SchedulerChoiceKind,
    policy: molten_core::fabric_time::SchedulerReplayPolicy,
) -> PlaybackSource {
    let (kind, handling, is_external_mutation) = match choice {
        molten_core::fabric_simulation::SchedulerChoiceKind::Runnable => {
            source(PlaybackSourceKind::SchedulerDecision, scheduler_handling(policy), false)
        }
        molten_core::fabric_simulation::SchedulerChoiceKind::MessageDelivery
        | molten_core::fabric_simulation::SchedulerChoiceKind::StorageCompletion
        | molten_core::fabric_simulation::SchedulerChoiceKind::ProcessLifecycle => {
            source(PlaybackSourceKind::AsyncEvent, PlaybackSourceHandling::RecordedObservation, false)
        }
        molten_core::fabric_simulation::SchedulerChoiceKind::TimerFire
        | molten_core::fabric_simulation::SchedulerChoiceKind::FaultActivation => {
            source(PlaybackSourceKind::AsyncEvent, PlaybackSourceHandling::Simulated, false)
        }
    };
    row(&format!("async:{}", choice.as_str()), kind, handling, is_external_mutation)
}

const fn scheduler_handling(policy: molten_core::fabric_time::SchedulerReplayPolicy) -> PlaybackSourceHandling {
    match policy {
        molten_core::fabric_time::SchedulerReplayPolicy::Deterministic => PlaybackSourceHandling::Deterministic,
        molten_core::fabric_time::SchedulerReplayPolicy::RecordedChoiceRequired => {
            PlaybackSourceHandling::RecordedObservation
        }
    }
}

fn row(
    identifier: &str,
    kind: PlaybackSourceKind,
    handling: PlaybackSourceHandling,
    is_external_mutation: bool,
) -> PlaybackSource {
    PlaybackSource {
        source_id: identifier.to_string(),
        kind,
        handling,
        is_external_mutation,
        is_sensitive: false,
    }
}

/// Every runtime source, in canonical identifier order.
// r[impl molten.world_replay_boundary.inventory]
pub fn runtime_playback_inputs(policy: molten_core::fabric_time::SchedulerReplayPolicy) -> Vec<PlaybackSource> {
    let mut sources = Vec::with_capacity(
        RUNTIME_HOSTCALLS
            .len()
            .saturating_add(EFFECT_KINDS.len())
            .saturating_add(ASYNC_CHOICES.len())
            .saturating_add(3),
    );
    sources.extend(RUNTIME_HOSTCALLS.into_iter().map(hostcall_source));
    sources.extend(EFFECT_KINDS.into_iter().map(effect_source));
    sources.extend(ASYNC_CHOICES.into_iter().map(|choice| async_source(choice, policy)));
    sources.push(row(CLOCK_VIRTUAL_TIME_SOURCE, PlaybackSourceKind::Clock, PlaybackSourceHandling::Simulated, false));
    sources.push(row(
        ENTROPY_SEEDED_STREAM_SOURCE,
        PlaybackSourceKind::Entropy,
        PlaybackSourceHandling::Simulated,
        false,
    ));
    sources.push(row(
        SCHEDULER_DECISION_SOURCE,
        PlaybackSourceKind::SchedulerDecision,
        scheduler_handling(policy),
        false,
    ));
    sources.sort_by(|left, right| left.source_id.cmp(&right.source_id));
    debug_assert_eq!(
        sources.len(),
        RUNTIME_HOSTCALLS
            .len()
            .saturating_add(EFFECT_KINDS.len())
            .saturating_add(ASYNC_CHOICES.len())
            .saturating_add(3)
    );
    debug_assert!(sources.windows(2).all(|pair| pair[0].source_id <= pair[1].source_id));
    sources
}

/// The identities a runtime inventory binds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeInventoryInput<'a> {
    pub profile_ref: &'a str,
    pub adapter_cohort_ref: &'a str,
    pub protection_profile_ref: &'a str,
    pub opaque_diagnostic_cohort_ref: Option<&'a str>,
    pub scheduler_policy: molten_core::fabric_time::SchedulerReplayPolicy,
    /// Sources whose recorded values must be stored protected.
    pub sensitive_source_ids: &'a [&'a str],
}

/// Build and identify the closed runtime inventory of one replay profile.
// r[impl molten.world_replay_boundary.inventory]
pub fn runtime_playback_inventory(
    input: &RuntimeInventoryInput<'_>,
) -> molten_node_host::error::Result<PlaybackSourceManifest> {
    let mut sources = runtime_playback_inputs(input.scheduler_policy);
    for source in &mut sources {
        source.is_sensitive = input.sensitive_source_ids.contains(&source.source_id.as_str());
    }
    let mut inventory = PlaybackSourceManifest {
        schema: REPLAY_SOURCE_INVENTORY_SCHEMA.to_string(),
        inventory_ref: String::new(),
        profile_ref: input.profile_ref.to_string(),
        adapter_cohort_ref: input.adapter_cohort_ref.to_string(),
        protection_profile_ref: input.protection_profile_ref.to_string(),
        opaque_diagnostic_cohort_ref: input.opaque_diagnostic_cohort_ref.map(ToString::to_string),
        sources,
    };
    inventory.inventory_ref = identify_playback_source_manifest(&inventory).map_err(|issue| {
        molten_node_host::error::Failure::invalid_harness(format!("replay source inventory identity failed: {issue:?}"))
    })?;
    let blockers = validate_playback_source_manifest(&inventory);
    if !blockers.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "replay source inventory is not closed: {blockers:?}"
        )));
    }
    debug_assert!(!inventory.inventory_ref.is_empty());
    debug_assert!(!inventory.sources.is_empty());
    Ok(inventory)
}
