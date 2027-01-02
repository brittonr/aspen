use molten_core::world_replay::*;

use super::super::*;
use super::fixture::*;
use super::ports::*;

const REGISTRY_READ: &str = "effect:registry-read";
const TRANSPORT_SEND: &str = "effect:transport-send";
const MESSAGE_DELIVERY: &str = "async:message-delivery";

/// The fixture boundary over the real runtime catalog: a protected registry
/// read in the first step, then a delivery and a sealed send in the second.
pub(super) fn fixture_boundary(trace: &PlaybackTransitionTrail) -> PlaybackSightingEdge {
    let adapter_cohort_ref = digest("replay-adapter-cohort");
    let protection_profile_ref = digest("replay-protection");
    let inventory = runtime_playback_inventory(&RuntimeInventoryInput {
        profile_ref: trace.profile.profile_ref.as_str(),
        adapter_cohort_ref: &adapter_cohort_ref,
        protection_profile_ref: &protection_profile_ref,
        opaque_diagnostic_cohort_ref: None,
        scheduler_policy: molten_core::fabric_time::SchedulerReplayPolicy::Deterministic,
        sensitive_source_ids: &[REGISTRY_READ],
    })
    .expect("runtime inventory");
    let (first, second) = (trace.steps[0].position, trace.steps[1].position);
    let slots = vec![
        fixture_slot(SlotFixture {
            step_position: first,
            logical_position: 0,
            source_id: REGISTRY_READ,
            operation: "registry-read-1",
        }),
        fixture_slot(SlotFixture {
            step_position: second,
            logical_position: 0,
            source_id: MESSAGE_DELIVERY,
            operation: "delivery-1",
        }),
        fixture_slot(SlotFixture {
            step_position: second,
            logical_position: 1,
            source_id: TRANSPORT_SEND,
            operation: "send-1",
        }),
    ];
    let observations = slots.iter().map(|slot| fixture_observation(&inventory, slot.clone())).collect();
    let mut reached_sources = [
        CLOCK_VIRTUAL_TIME_SOURCE,
        ENTROPY_SEEDED_STREAM_SOURCE,
        SCHEDULER_DECISION_SOURCE,
        REGISTRY_READ,
        MESSAGE_DELIVERY,
        TRANSPORT_SEND,
    ]
    .map(ToString::to_string)
    .to_vec();
    reached_sources.sort();
    let mut ledger = PlaybackSightingLedger {
        schema: REPLAY_OBSERVATION_LEDGER_SCHEMA.to_string(),
        ledger_ref: String::new(),
        inventory_ref: inventory.inventory_ref.clone(),
        trace_ref: trace.trace_ref.clone(),
        reached_sources,
        slots,
        observations,
    };
    ledger.ledger_ref = identify_playback_sighting_ledger(&ledger).expect("ledger identity");
    assert_eq!(ledger.slots.len(), ledger.observations.len());
    assert!(!ledger.ledger_ref.is_empty());
    PlaybackSightingEdge {
        inventory,
        ledger,
        opaque_diagnostics: Vec::new(),
    }
}

struct SlotFixture<'a> {
    step_position: u64,
    logical_position: u64,
    source_id: &'a str,
    operation: &'a str,
}

fn fixture_slot(spec: SlotFixture<'_>) -> PlaybackSightingSlot {
    PlaybackSightingSlot {
        step_position: spec.step_position,
        logical_position: spec.logical_position,
        source_id: spec.source_id.to_string(),
        operation_id: spec.operation.to_string(),
        request_ref: digest(&format!("{}-request", spec.operation)),
    }
}

fn fixture_observation(inventory: &PlaybackSourceManifest, slot: PlaybackSightingSlot) -> RecordedPlaybackSighting {
    let is_sensitive = inventory.source(&slot.source_id).is_some_and(|source| source.is_sensitive);
    let mut observation = RecordedPlaybackSighting {
        observation_ref: String::new(),
        outcome: PlaybackSightingOutcome::Result {
            result_ref: digest(&format!("{}-result", slot.operation_id)),
            length_bytes: 16,
        },
        slot,
        protection: if is_sensitive {
            PlaybackMemberProtection::Ciphertext {
                descriptor_ref: digest("replay-observation-key"),
            }
        } else {
            PlaybackMemberProtection::Public
        },
        protection_profile_ref: inventory.protection_profile_ref.clone(),
        adapter_cohort_ref: inventory.adapter_cohort_ref.clone(),
        arrival_observation: None,
    };
    observation.observation_ref = identify_recorded_playback_sighting(&observation).expect("observation identity");
    assert!(!observation.observation_ref.is_empty());
    assert_eq!(is_sensitive, matches!(observation.protection, PlaybackMemberProtection::Ciphertext { .. }));
    observation
}

/// The demands a faithful transition makes, by step.
pub(super) fn faithful_demands(
    boundary: &PlaybackSightingEdge,
) -> std::collections::BTreeMap<u64, Vec<PlaybackObservationDemand>> {
    let mut demands = std::collections::BTreeMap::<u64, Vec<PlaybackObservationDemand>>::new();
    for slot in &boundary.ledger.slots {
        demands.entry(slot.step_position).or_default().push(PlaybackObservationDemand {
            step_position: slot.step_position,
            logical_position: slot.logical_position,
            source_id: slot.source_id.clone(),
            operation_id: slot.operation_id.clone(),
            request_ref: slot.request_ref.clone(),
        });
    }
    demands
}

// r[verify molten.world_replay_boundary.inventory]
#[test]
fn the_runtime_catalog_binds_every_hostcall_effect_and_async_kind_once() {
    let sources = runtime_playback_inputs(molten_core::fabric_time::SchedulerReplayPolicy::RecordedChoiceRequired);
    let identifiers = sources.iter().map(|source| source.source_id.as_str()).collect::<Vec<_>>();
    let mut unique = identifiers.clone();
    unique.dedup();
    assert_eq!(identifiers, unique, "canonical order without duplicates");
    for expected in [
        "hostcall:send",
        "hostcall:subscribe",
        "hostcall:blob-get",
        "hostcall:blob-put",
        "effect:store-write",
        "effect:clock-read",
        "async:message-delivery",
        "async:timer-fire",
        CLOCK_VIRTUAL_TIME_SOURCE,
        ENTROPY_SEEDED_STREAM_SOURCE,
        SCHEDULER_DECISION_SOURCE,
    ] {
        assert!(identifiers.contains(&expected), "{expected} is declared");
    }
    assert_eq!(sources.len(), 4 + 7 + 6 + 3, "every hostcall, effect kind, async kind, clock, entropy, scheduler");
    for source in sources.iter().filter(|source| source.is_external_mutation) {
        assert_eq!(source.handling, PlaybackSourceHandling::RecordedObservation, "{} is sealed", source.source_id);
    }
    let scheduler = sources.iter().find(|source| source.source_id == SCHEDULER_DECISION_SOURCE).expect("scheduler");
    assert_eq!(scheduler.handling, PlaybackSourceHandling::RecordedObservation, "recorded choices are observations");
}

// r[verify molten.world_replay_boundary.effect_sealing]
// r[verify molten.world_replay_boundary.verification]
#[test]
fn playback_returns_captured_observations_and_never_repeats_the_send() {
    let fixture = harness(PlaybackProfileKind::Logical);
    let mut transitions = Transitions::demanding(faithful_demands(&fixture.request.boundary));
    let outcome = super::run::execute_with_transitions(&fixture, &mut transitions).expect("sealed replay");
    assert_eq!(outcome.receipt.decision, PlaybackReceiptDecision::Replayed);
    let served = fixture
        .request
        .boundary
        .ledger
        .observations
        .iter()
        .map(|observation| observation.observation_ref.clone());
    assert_eq!(transitions.served, served.collect::<Vec<_>>(), "observations are served in logical order");
    assert_eq!(outcome.receipt.boundary.sealed_effects, 1, "the recorded send is returned sealed");
    assert_eq!(outcome.receipt.boundary.repeated_effect_attempts, 0);
    assert_eq!(outcome.receipt.boundary.claims, vec![PlaybackEdgeClaim::LogicalReplayForProfile]);
    assert_eq!(outcome.plan.ledger_ref, fixture.request.boundary.ledger.ledger_ref);
}

// r[verify molten.world_replay_boundary.effect_sealing]
#[test]
fn an_adapter_that_attempts_the_original_effect_fails_the_playback() {
    let fixture = harness(PlaybackProfileKind::Logical);
    let mut transitions = Transitions::demanding(faithful_demands(&fixture.request.boundary));
    transitions.attempt_effect = Some(TRANSPORT_SEND.to_string());
    let error =
        super::run::execute_with_transitions(&fixture, &mut transitions).expect_err("an attempted effect fails replay");
    assert!(error.to_string().contains("denied the original effect"), "{error}");
}

// r[verify molten.world_replay_boundary.completeness]
// r[verify molten.world_replay_boundary.ordering]
#[test]
fn an_unknown_reordered_misbound_or_skipped_demand_fails_the_playback() {
    let fixture = harness(PlaybackProfileKind::Logical);
    let second = fixture.request.trace.steps[1].position;
    let mut cases = Vec::new();
    let mut unknown = faithful_demands(&fixture.request.boundary);
    unknown.get_mut(&second).expect("second step")[0].source_id = "hostcall:undeclared".to_string();
    cases.push(("unknown source", unknown));
    let mut reordered = faithful_demands(&fixture.request.boundary);
    reordered.get_mut(&second).expect("second step").reverse();
    cases.push(("out of logical order", reordered));
    let mut misbound = faithful_demands(&fixture.request.boundary);
    misbound.get_mut(&second).expect("second step")[1].request_ref = digest("another-request");
    cases.push(("another request", misbound));
    let mut skipped = faithful_demands(&fixture.request.boundary);
    skipped.get_mut(&second).expect("second step").pop();
    cases.push(("unconsumed", skipped));
    for (expected, demands) in cases {
        let mut transitions = Transitions::demanding(demands);
        let error = super::run::execute_with_transitions(&fixture, &mut transitions).expect_err(expected);
        assert!(error.to_string().contains(expected), "{expected}: {error}");
    }
}

// r[verify molten.world_commit.replay_sealed_observation_and_full_comparison]
#[test]
fn a_denied_demand_is_not_consumed_and_fails_the_step_even_when_ignored() {
    let fixture = harness(PlaybackProfileKind::Logical);
    let first = fixture.request.trace.steps[0].position;
    let faithful = faithful_demands(&fixture.request.boundary);
    let bound = faithful.get(&first).expect("first step")[0].clone();
    let mut misbound = bound.clone();
    misbound.request_ref = digest("another-request");

    let mut observations =
        CapturedPlaybackObservations::new(&fixture.request.boundary, &fixture.request.trace).expect("sealed");
    let error = observations.observe(&misbound).expect_err("misbound demand denied");
    assert!(error.to_string().contains("another request"), "{error}");
    assert_eq!(observations.demand_violations(), 1);
    let served = observations.observe(&bound).expect("the denied slot stays pending for its true request");
    assert_eq!(served.slot.request_ref, bound.request_ref);
    let error = observations.finish_step(first).expect_err("the recorded violation fails the step");
    assert!(error.to_string().contains("denied observation demand"), "{error}");

    let mut faithful_observations =
        CapturedPlaybackObservations::new(&fixture.request.boundary, &fixture.request.trace).expect("sealed");
    faithful_observations.observe(&bound).expect("faithful demand");
    faithful_observations.finish_step(first).expect("a faithful step finishes");
    assert_eq!(faithful_observations.demand_violations(), 0);
}

// r[verify molten.world_commit.replay_sealed_observation_and_full_comparison]
#[test]
fn a_transition_that_swallows_a_misbound_demand_error_fails_the_playback() {
    let fixture = harness(PlaybackProfileKind::Logical);
    let second = fixture.request.trace.steps[1].position;
    let mut misbound = faithful_demands(&fixture.request.boundary);
    misbound.get_mut(&second).expect("second step")[1].request_ref = digest("another-request");
    let mut transitions = Transitions::demanding(misbound);
    transitions.ignore_denials = true;
    let error =
        super::run::execute_with_transitions(&fixture, &mut transitions).expect_err("the swallowed denial still fails");
    assert!(error.to_string().contains("denied observation demand"), "{error}");

    let mut faithful = Transitions::for_fixture(&fixture);
    faithful.ignore_denials = true;
    let outcome = super::run::execute_with_transitions(&fixture, &mut faithful).expect("faithful replay");
    assert_eq!(outcome.receipt.decision, PlaybackReceiptDecision::Replayed);
}
