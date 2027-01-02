//! Positive and negative tests for offline deterministic `TimeTravelSession` and replay refusal.

use alloc::collections::*;

use super::*;

fn entries(pairs: &[(&str, &[u8])]) -> BTreeMap<String, Vec<u8>> {
    pairs.iter().map(|(k, v)| ((*k).to_string(), (*v).to_vec())).collect()
}

fn complete_flight_capsule() -> FlightCapsule {
    let root0 = test_ref("empty-root-0");
    let turns = complete_flight_turns(root0.clone());
    debug_assert_eq!(turns.len(), 3);
    debug_assert_eq!(turns[0].before_state_root, root0);
    FlightCapsule {
        schema: FLIGHT_CAPSULE_SCHEMA.to_string(),
        capsule_id: "cap-replay-01".to_string(),
        kind: CapsuleKind::ReplayComplete,
        capture_grant_generation: 7,
        eviction_watermark: EvictionWatermark::zero(),
        closure: CapsuleClosure {
            starting_state_root: root0,
            starting_state_entries: BTreeMap::new(),
            artifact_refs: vec![test_ref("artifact-component")],
            schema_refs: vec![test_ref("schema-v1")],
            policy_refs: vec![test_ref("policy-v1")],
            is_closure_complete: true,
        },
        turns,
    }
}

fn complete_flight_turns(root0: String) -> Vec<CapsuleTurnRecord> {
    let root1 = test_ref("state-root-1");
    let root2 = test_ref("state-root-2");
    let root3 = test_ref("state-root-3");
    let turns = vec![
        CapsuleTurnRecord {
            turn_index: 0,
            turn_ref: test_ref("turn-0"),
            actor: "actor:ledger".to_string(),
            actor_incarnation_id: Some("inc-ledger".to_string()),
            actor_generation: Some(1),
            cause_kind: "external".to_string(),
            causal_parent_ref: Some(test_ref("cross-node-parent-0")),
            before_state_root: root0,
            after_state_root: root1.clone(),
            state_entries_after: entries(&[("account/alice", b"100"), ("status", b"open")]),
            effects: vec![CapsuleEffectRecord {
                sequence: 0,
                effect_kind: "clock".to_string(),
                input_bytes: b"tick".to_vec(),
                output_bytes: b"1000".to_vec(),
                is_redacted: false,
                is_non_exportable: false,
            }],
        },
        CapsuleTurnRecord {
            turn_index: 1,
            turn_ref: test_ref("turn-1"),
            actor: "actor:ledger".to_string(),
            actor_incarnation_id: Some("inc-ledger".to_string()),
            actor_generation: Some(1),
            cause_kind: "prior-turn".to_string(),
            causal_parent_ref: Some(test_ref("cross-node-parent-0")),
            before_state_root: root1,
            after_state_root: root2.clone(),
            state_entries_after: entries(&[("account/alice", b"75"), ("account/bob", b"25"), ("status", b"open")]),
            effects: Vec::new(),
        },
        CapsuleTurnRecord {
            turn_index: 2,
            turn_ref: test_ref("turn-2"),
            actor: "actor:ledger".to_string(),
            actor_incarnation_id: Some("inc-ledger".to_string()),
            actor_generation: Some(1),
            cause_kind: "prior-turn".to_string(),
            causal_parent_ref: Some(test_ref("cross-node-parent-0")),
            before_state_root: root2,
            after_state_root: root3,
            state_entries_after: entries(&[("account/alice", b"75"), ("account/bob", b"25")]),
            effects: Vec::new(),
        },
    ];
    debug_assert_eq!(turns.len(), 3);
    debug_assert_eq!(turns[0].after_state_root, turns[1].before_state_root);
    turns
}

// r[verify molten.operator_workflow.live_tui_and_time_travel_debugger]
// r[verify molten.runtime_spine.causal_index_and_live_capsule_capture]
#[test]
fn debugger_session_steps_forward_backward_jumps_and_computes_deterministic_diffs() {
    let capsule = complete_flight_capsule();
    let mut session = TimeTravelSession::open_exact_replay(capsule.clone()).expect("open ReplayComplete");

    assert!(session.is_network_disabled());
    assert_eq!(session.cursor(), 0);
    assert_eq!(session.turn_count(), 3);
    assert_eq!(session.current_state_root(), capsule.closure.starting_state_root);
    assert!(session.current_state_entries().is_empty(), "starts from empty state root");
    assert_eq!(session.step_backward(), Err(TimeTravelIssue::AtStartOfTrace));
    assert_eq!(session.diff_current_turn(), Err(TimeTravelIssue::AtStartOfTrace));

    let t0 = session.step_forward().expect("step 0").turn_index;
    assert_eq!(t0, 0);
    assert_eq!(session.cursor(), 1);
    let diff0 = session.diff_current_turn().expect("diff turn 0");
    assert_eq!(diff0.added, entries(&[("account/alice", b"100"), ("status", b"open")]));
    assert!(diff0.removed.is_empty());
    assert!(diff0.changed.is_empty());

    let t1 = session.step_forward().expect("step 1").turn_index;
    assert_eq!(t1, 1);
    let diff1 = session.diff_current_turn().expect("diff turn 1");
    assert_eq!(diff1.added, entries(&[("account/bob", b"25")]));
    assert_eq!(
        diff1.changed.get("account/alice"),
        Some(&StateEntryChange {
            before: b"100".to_vec(),
            after: b"75".to_vec(),
        })
    );

    let t2 = session.step_forward().expect("step 2").turn_index;
    assert_eq!(t2, 2);
    let diff2 = session.diff_current_turn().expect("diff turn 2");
    assert_eq!(diff2.removed, entries(&[("status", b"open")]));
    assert_eq!(session.step_forward(), Err(TimeTravelIssue::AtEndOfTrace));

    assert_eq!(session.step_backward(), Ok(2));
    assert_eq!(session.current_state_root(), capsule.turns[1].after_state_root);
    assert_eq!(session.jump_to_turn(0), Ok(0));
    assert!(session.current_state_entries().is_empty());
    assert_eq!(
        session.jump_to_turn(4),
        Err(TimeTravelIssue::CursorOutOfBounds {
            requested: 4,
            maximum: 3
        })
    );

    let full_diff = session
        .diff_between(CursorRange {
            from_cursor: 0,
            to_cursor: 3,
        })
        .expect("diff 0..3");
    assert_eq!(full_diff.added, entries(&[("account/alice", b"75"), ("account/bob", b"25")]));
}

// r[verify molten.operator_workflow.live_tui_and_time_travel_debugger]
#[test]
fn debugger_first_divergence_pinpoints_exact_turn_and_key_across_tamper_modes() {
    let capsule = complete_flight_capsule();
    let session = TimeTravelSession::open_exact_replay(capsule.clone()).expect("open session");
    let matching: Vec<ReplayTurnOutcome> = capsule.turns.iter().map(ReplayTurnOutcome::from_recorded_turn).collect();
    assert_eq!(session.first_divergence(&matching), None, "identical replay has zero divergence");

    let mut tampered_state = matching.clone();
    tampered_state[1].after_state_root = test_ref("tampered-root-2");
    tampered_state[1].state_entries_after.insert("account/bob".to_string(), b"99".to_vec());
    let div = session.first_divergence(&tampered_state).expect("detect state divergence");
    assert_eq!(div.turn_index, 1);
    assert_eq!(div.kind, TimeTravelDivergenceKind::StateRootMismatch);
    assert_eq!(div.first_diverging_key.as_deref(), Some("account/bob"));

    let mut forged_root = matching.clone();
    forged_root[2].state_entries_after.insert("account/alice".to_string(), b"0".to_vec());
    let div = session.first_divergence(&forged_root).expect("detect forged root entry drift");
    assert_eq!(div.turn_index, 2);
    assert_eq!(div.kind, TimeTravelDivergenceKind::StateEntryMismatch);
    assert_eq!(div.first_diverging_key.as_deref(), Some("account/alice"));

    let mut tampered_cause = matching.clone();
    tampered_cause[0].causal_parent_ref = Some(test_ref("other-parent"));
    let div = session.first_divergence(&tampered_cause).expect("detect causal index divergence");
    assert_eq!(div.turn_index, 0);
    assert_eq!(div.kind, TimeTravelDivergenceKind::CausalIndexMismatch);

    let mut tampered_effect = matching.clone();
    tampered_effect[0].effects[0].output_bytes = b"9999".to_vec();
    let div = session.first_divergence(&tampered_effect).expect("detect effect divergence");
    assert_eq!(div.turn_index, 0);
    assert_eq!(div.kind, TimeTravelDivergenceKind::EffectMismatch);

    let div_missing = session.first_divergence(&matching[..2]).expect("detect missing turn");
    assert_eq!(div_missing.turn_index, 2);
    assert_eq!(div_missing.kind, TimeTravelDivergenceKind::MissingTurn);

    let mut extra = matching;
    let mut extra_turn = extra[2].clone();
    extra_turn.turn_index = 3;
    extra.push(extra_turn);
    let div_extra = session.first_divergence(&extra).expect("detect extra turn");
    assert_eq!(div_extra.turn_index, 3);
    assert_eq!(div_extra.kind, TimeTravelDivergenceKind::UnexpectedExtraTurn);
}

// r[verify molten.runtime_spine.causal_index_and_live_capsule_capture]
// r[verify molten.operator_workflow.live_tui_and_time_travel_debugger]
#[test]
fn offline_session_refuses_diagnostic_redacted_evicted_and_non_exportable_capsules_fail_closed() {
    let base = complete_flight_capsule();

    let diagnostic = seal_diagnostic_capsule(&base, &RedactionPolicy::strict_default());
    let issues = TimeTravelSession::open_exact_replay(diagnostic).expect_err("redacted capsule denied");
    assert!(issues.contains(&CapsuleIssue::ExactReplayDeniedRedactedCapsule));

    let mut evicted = base.clone();
    evicted.eviction_watermark = EvictionWatermark {
        evicted_turn_count: 2,
        earliest_retained_turn_index: 2,
    };
    for (offset, turn) in evicted.turns.iter_mut().enumerate() {
        turn.turn_index = 2 + u64::try_from(offset).expect("small offset");
    }
    let issues = TimeTravelSession::open_exact_replay(evicted).expect_err("evicted capsule denied");
    assert!(issues.contains(&CapsuleIssue::ExactReplayDeniedEvictedTurns {
        evicted_turn_count: 2,
        earliest_retained_turn_index: 2,
    }));

    let mut redacted_effect = base.clone();
    redacted_effect.turns[0].effects[0].is_redacted = true;
    let issues = TimeTravelSession::open_exact_replay(redacted_effect).expect_err("redacted effect denied");
    assert!(issues.contains(&CapsuleIssue::ExactReplayDeniedRedactedEffect {
        turn_index: 0,
        sequence: 0,
    }));

    let mut non_exportable = base.clone();
    non_exportable.turns[0].effects[0].is_non_exportable = true;
    let issues = TimeTravelSession::open_exact_replay(non_exportable).expect_err("non-exportable effect denied");
    assert!(issues.contains(&CapsuleIssue::NonExportableEffectBlocksReplayComplete {
        turn_index: 0,
        sequence: 0,
    }));

    let mut broken_chain = base;
    broken_chain.closure.is_closure_complete = false;
    broken_chain.turns[1].before_state_root = test_ref("wrong-parent-root");
    let issues = TimeTravelSession::open_exact_replay(broken_chain).expect_err("broken chain denied");
    assert!(issues.contains(&CapsuleIssue::IncompleteClosure("closure_marked_incomplete")));
    assert!(issues.contains(&CapsuleIssue::StateRootChainBroken { turn_index: 1 }));
}
