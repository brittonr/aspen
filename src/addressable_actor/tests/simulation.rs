use molten_core::addressable_actor::*;

use super::super::*;
use super::support::*;

const SIMULATION_EFFECT_COUNT: usize = 2;

// r[verify molten.addressable_actor.verification]
#[test]
fn deterministic_replays_sleep_wake_lifecycle_exactly() {
    let profile = profile();
    let actor_key = key();
    let reason = message_wake();
    let wake_ref = identify_entity_wake(&reason);
    let steps = vec![
        Step {
            operation_id: "wake-message".to_string(),
            logical_tick: INITIAL_TICK,
            operation: EntityOperation::Wake { reason },
        },
        Step {
            operation_id: "start-complete".to_string(),
            logical_tick: INITIAL_TICK,
            operation: EntityOperation::StartSucceeded { wake_ref },
        },
    ];
    let script = vec![EffectDisposition::Succeeded; SIMULATION_EFFECT_COUNT];
    let first = simulate_sequence(SequenceRunInput {
        profile: &profile,
        actor_key: &actor_key,
        system_extension_manifest_ref: &reference("system-extension-manifest"),
        placement_ref: &reference("placement"),
        steps: &steps,
        scripted_effects: &script,
    })
    .expect("first simulation");
    let second = simulate_sequence(SequenceRunInput {
        profile: &profile,
        actor_key: &actor_key,
        system_extension_manifest_ref: &reference("system-extension-manifest"),
        placement_ref: &reference("placement"),
        steps: &steps,
        scripted_effects: &script,
    })
    .expect("second simulation");

    assert_eq!(first.receipt_refs, second.receipt_refs);
    assert_eq!(first.final_state, second.final_state);
    assert_eq!(first.final_state.state.phase, EntityPhase::Running);
    assert!(first.deterministic);
    assert!(!first.authorizes_production);
}

#[test]
fn preserves_unknown_effect_without_automatic_follow_up() {
    let profile = profile();
    let actor_key = key();
    let steps = [Step {
        operation_id: "wake-message".to_string(),
        logical_tick: INITIAL_TICK,
        operation: EntityOperation::Wake { reason: message_wake() },
    }];
    let report = simulate_sequence(SequenceRunInput {
        profile: &profile,
        actor_key: &actor_key,
        system_extension_manifest_ref: &reference("system-extension-manifest"),
        placement_ref: &reference("placement"),
        steps: &steps,
        scripted_effects: &[EffectDisposition::Unknown],
    })
    .expect("unknown simulation");

    assert_eq!(report.effect_observations.len(), 1);
    assert_eq!(report.final_state.state.phase, EntityPhase::Degraded);
    assert!(report.final_state.state.unknown_effect_ref.is_some());
    assert!(!report.authorizes_production);
}
