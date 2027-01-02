//! A complete observation boundary for the replay fixtures.
//!
//! The inventory covers each handling class and an unreached unsupported
//! hostcall. The ledger records one sensitive external read, two asynchronous
//! deliveries whose wall-clock arrivals run opposite to their logical order,
//! and one sealed external send.

use super::super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(crate) const CLOCK: &str = "clock:virtual-time";
pub(crate) const ENTROPY: &str = "entropy:seeded-stream";
pub(crate) const SCHEDULER: &str = "scheduler:decision";
pub(crate) const DELIVERY: &str = "async:message-delivery";
pub(crate) const SEND: &str = "effect:transport-send";
pub(crate) const REGISTRY: &str = "read:registry";
pub(crate) const BLOB_PUT: &str = "hostcall:blob-put";

#[derive(Clone, Copy)]
struct SourceFlags {
    is_external_mutation: bool,
    is_sensitive: bool,
}

fn source(
    source_id: &str,
    kind: PlaybackSourceKind,
    handling: PlaybackSourceHandling,
    flags: SourceFlags,
) -> PlaybackSource {
    let is_external_mutation = flags.is_external_mutation;
    let is_sensitive = flags.is_sensitive;
    PlaybackSource {
        source_id: source_id.to_string(),
        kind,
        handling,
        is_external_mutation,
        is_sensitive,
    }
}

pub(crate) fn frozen_inventory(trace: &PlaybackTransitionTrail) -> PlaybackSourceManifest {
    let mut sources = vec![
        source(CLOCK, PlaybackSourceKind::Clock, PlaybackSourceHandling::Simulated, SourceFlags {
            is_external_mutation: false,
            is_sensitive: false,
        }),
        source(ENTROPY, PlaybackSourceKind::Entropy, PlaybackSourceHandling::Simulated, SourceFlags {
            is_external_mutation: false,
            is_sensitive: false,
        }),
        source(
            SCHEDULER,
            PlaybackSourceKind::SchedulerDecision,
            PlaybackSourceHandling::Deterministic,
            SourceFlags {
                is_external_mutation: false,
                is_sensitive: false,
            },
        ),
        source(DELIVERY, PlaybackSourceKind::AsyncEvent, PlaybackSourceHandling::RecordedObservation, SourceFlags {
            is_external_mutation: false,
            is_sensitive: false,
        }),
        source(SEND, PlaybackSourceKind::EffectPort, PlaybackSourceHandling::RecordedObservation, SourceFlags {
            is_external_mutation: true,
            is_sensitive: false,
        }),
        source(
            REGISTRY,
            PlaybackSourceKind::ExternalRead,
            PlaybackSourceHandling::RecordedObservation,
            SourceFlags {
                is_external_mutation: false,
                is_sensitive: true,
            },
        ),
        source(BLOB_PUT, PlaybackSourceKind::Hostcall, PlaybackSourceHandling::Unsupported, SourceFlags {
            is_external_mutation: true,
            is_sensitive: false,
        }),
    ];
    sources.sort_by(|left, right| left.source_id.cmp(&right.source_id));
    let inventory = reidentify_inventory(PlaybackSourceManifest {
        schema: REPLAY_SOURCE_INVENTORY_SCHEMA.to_string(),
        inventory_ref: String::new(),
        profile_ref: trace.profile.profile_ref.as_str().to_string(),
        adapter_cohort_ref: super::fixture::digest("adapter-cohort"),
        protection_profile_ref: super::fixture::digest("protection-profile"),
        opaque_diagnostic_cohort_ref: Some(super::fixture::digest("chaoscontrol-native-cohort")),
        sources,
    });
    debug_assert!(inventory.sources.windows(2).all(|pair| pair[0].source_id < pair[1].source_id));
    debug_assert!(valid_reference(&inventory.inventory_ref));
    inventory
}

pub(crate) fn reidentify_inventory(mut inventory: PlaybackSourceManifest) -> PlaybackSourceManifest {
    inventory.inventory_ref = identify_playback_source_manifest(&inventory).expect("inventory identity");
    inventory
}

pub(crate) struct SlotSpec<'a> {
    pub(crate) step_position: u64,
    pub(crate) logical_position: u64,
    pub(crate) source_id: &'a str,
    pub(crate) operation: &'a str,
}

pub(crate) fn slot(spec: SlotSpec<'_>) -> PlaybackSightingSlot {
    PlaybackSightingSlot {
        step_position: spec.step_position,
        logical_position: spec.logical_position,
        source_id: spec.source_id.to_string(),
        operation_id: spec.operation.to_string(),
        request_ref: super::fixture::digest(&format!("{}-request", spec.operation)),
    }
}

pub(crate) fn record(
    inventory: &PlaybackSourceManifest,
    slot: PlaybackSightingSlot,
    arrival_observation: Option<u64>,
) -> RecordedPlaybackSighting {
    let is_sensitive = inventory.source(&slot.source_id).is_some_and(|source| source.is_sensitive);
    let protection = if is_sensitive {
        PlaybackMemberProtection::Ciphertext {
            descriptor_ref: super::fixture::digest("observation-encryption"),
        }
    } else {
        PlaybackMemberProtection::Public
    };
    let recorded = reidentify_observation(RecordedPlaybackSighting {
        observation_ref: String::new(),
        outcome: PlaybackSightingOutcome::Result {
            result_ref: super::fixture::digest(&format!("{}-result", slot.operation_id)),
            length_bytes: 32,
        },
        slot,
        protection,
        protection_profile_ref: inventory.protection_profile_ref.clone(),
        adapter_cohort_ref: inventory.adapter_cohort_ref.clone(),
        arrival_observation,
    });
    debug_assert!(valid_reference(&recorded.observation_ref));
    debug_assert!(!is_sensitive || recorded.protection != PlaybackMemberProtection::Public);
    recorded
}

pub(crate) fn reidentify_observation(mut observation: RecordedPlaybackSighting) -> RecordedPlaybackSighting {
    observation.observation_ref = identify_recorded_playback_sighting(&observation).expect("observation identity");
    observation
}

pub(crate) fn reidentify_ledger(mut ledger: PlaybackSightingLedger) -> PlaybackSightingLedger {
    ledger.ledger_ref = identify_playback_sighting_ledger(&ledger).expect("ledger identity");
    ledger
}

pub(crate) fn frozen_boundary(trace: &PlaybackTransitionTrail) -> PlaybackSightingEdge {
    let inventory = frozen_inventory(trace);
    let first = trace.steps[0].position;
    let second = trace.steps[1].position;
    let slots = vec![
        slot(SlotSpec {
            step_position: first,
            logical_position: 0,
            source_id: REGISTRY,
            operation: "read-1",
        }),
        slot(SlotSpec {
            step_position: first,
            logical_position: 1,
            source_id: DELIVERY,
            operation: "delivery-1",
        }),
        slot(SlotSpec {
            step_position: second,
            logical_position: 0,
            source_id: SEND,
            operation: "send-1",
        }),
        slot(SlotSpec {
            step_position: second,
            logical_position: 1,
            source_id: DELIVERY,
            operation: "delivery-2",
        }),
    ];
    let arrivals = [None, Some(900), None, Some(100)];
    let observations = slots
        .iter()
        .cloned()
        .zip(arrivals)
        .map(|(slot, arrival)| record(&inventory, slot, arrival))
        .collect();
    let mut reached_sources = vec![CLOCK, ENTROPY, SCHEDULER, DELIVERY, SEND, REGISTRY]
        .into_iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    reached_sources.sort();
    let ledger = reidentify_ledger(PlaybackSightingLedger {
        schema: REPLAY_OBSERVATION_LEDGER_SCHEMA.to_string(),
        ledger_ref: String::new(),
        inventory_ref: inventory.inventory_ref.clone(),
        trace_ref: trace.trace_ref.clone(),
        reached_sources,
        slots,
        observations,
    });
    debug_assert_eq!(ledger.slots.len(), ledger.observations.len());
    debug_assert!(ledger.reached_sources.windows(2).all(|pair| pair[0] < pair[1]));
    PlaybackSightingEdge {
        inventory,
        ledger,
        opaque_diagnostics: Vec::new(),
    }
}

/// The capsule members a boundary adds to the fixture closure.
pub(crate) fn with_boundary_closure(
    additional: &[PlaybackClosureRequirement],
    boundary: &PlaybackSightingEdge,
) -> Vec<PlaybackClosureRequirement> {
    let mut requirements = additional.to_vec();
    requirements.extend(required_playback_boundary_bundle(boundary));
    requirements
}
