//! Hegel property tests for C6 `DiagnosticRedacted`/evicted-watermark exact-replay refusal and
//! `TimeTravelSession` step/backstep/diff/`first_divergence` determinism.
// r[verify molten.runtime_spine.causal_index_and_live_capsule_capture]
// r[verify molten.operator_workflow.live_tui_and_time_travel_debugger]

fn digest_of(tag: &str) -> String {
    molten_preserves_core::identity::ContentRef::of_bytes(tag.as_bytes()).into_string()
}

fn build_hegel_turns(
    tc: &hegel::TestCase,
    turn_count: u64,
    start_root: &str,
) -> Vec<molten_core::fabric_observability::CapsuleTurnRecord> {
    let mut state = std::collections::BTreeMap::new();
    state.insert("counter".to_string(), b"0".to_vec());
    let mut turns = Vec::with_capacity(usize::try_from(turn_count).expect("turn count"));
    let mut prev_root = start_root.to_string();
    for idx in 0..turn_count {
        let key_pick = tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(2));
        let val_num = tc.draw(hegel::generators::integers::<u16>().min_value(1).max_value(999));
        let key_name = match key_pick {
            0 => "counter",
            1 => "alpha",
            _ => "beta",
        };
        const MAX_HEGEL_STATE_KEYS: usize = 3;
        if key_pick == 2 && tc.draw(hegel::generators::booleans()) {
            state.remove(key_name);
        } else if let Some(slot) = state.get_mut(key_name) {
            *slot = format!("{val_num}").into_bytes();
        } else if state.len() < MAX_HEGEL_STATE_KEYS {
            state.insert(key_name.to_string(), format!("{val_num}").into_bytes());
        }
        let next_root = digest_of(&format!("hegel-root-{idx}-{key_name}-{val_num}"));
        turns.push(molten_core::fabric_observability::CapsuleTurnRecord {
            turn_index: idx,
            turn_ref: digest_of(&format!("hegel-turn-{idx}")),
            actor: "actor:hegel".to_string(),
            actor_incarnation_id: Some("inc-hegel".to_string()),
            actor_generation: Some(1),
            cause_kind: "external-rpc".to_string(),
            causal_parent_ref: Some(digest_of(&format!("hegel-parent-{idx}"))),
            before_state_root: prev_root,
            after_state_root: next_root.clone(),
            state_entries_after: state.clone(),
            effects: vec![molten_core::fabric_observability::CapsuleEffectRecord {
                sequence: 0,
                effect_kind: "state.put".to_string(),
                input_bytes: format!("{key_name}={val_num}").into_bytes(),
                output_bytes: b"ok".to_vec(),
                is_redacted: false,
                is_non_exportable: false,
            }],
        });
        prev_root = next_root;
    }
    debug_assert_eq!(turns.len() as u64, turn_count);
    debug_assert!(!prev_root.is_empty());
    turns
}

struct HegelCapsuleSpec {
    turn_count: u64,
    kind: molten_core::fabric_observability::CapsuleKind,
    evicted: u64,
}

fn build_hegel_capsule(
    tc: &hegel::TestCase,
    spec: HegelCapsuleSpec,
) -> molten_core::fabric_observability::FlightCapsule {
    let start_root = digest_of("hegel-start-root");
    let turns = build_hegel_turns(tc, spec.turn_count, &start_root);
    let mut start_entries = std::collections::BTreeMap::new();
    start_entries.insert("counter".to_string(), b"0".to_vec());
    debug_assert_eq!(turns.len() as u64, spec.turn_count);
    debug_assert!(!start_entries.is_empty());
    molten_core::fabric_observability::FlightCapsule {
        schema: molten_core::fabric_observability::FLIGHT_CAPSULE_SCHEMA.to_string(),
        capsule_id: "cap-hegel-1".to_string(),
        kind: spec.kind,
        capture_grant_generation: 1,
        eviction_watermark: molten_core::fabric_observability::EvictionWatermark {
            evicted_turn_count: spec.evicted,
            earliest_retained_turn_index: spec.evicted,
        },
        closure: molten_core::fabric_observability::CapsuleClosure {
            starting_state_root: start_root,
            starting_state_entries: start_entries,
            artifact_refs: vec![digest_of("art-1")],
            schema_refs: vec![digest_of("schema-1")],
            policy_refs: vec![digest_of("policy-1")],
            is_closure_complete: true,
        },
        turns,
    }
}

#[hegel::test(test_cases = 100, derandomize = true, database = None)]
fn hegel_redacted_or_evicted_capsules_refuse_exact_replay_and_scope_fencing_holds(tc: hegel::TestCase) {
    let is_replay_complete = tc.draw(hegel::generators::booleans());
    let evicted = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(3));
    let is_closure_complete = tc.draw(hegel::generators::booleans());
    let kind = if is_replay_complete {
        molten_core::fabric_observability::CapsuleKind::ReplayComplete
    } else {
        molten_core::fabric_observability::CapsuleKind::DiagnosticRedacted
    };
    let mut capsule = build_hegel_capsule(&tc, HegelCapsuleSpec {
        turn_count: 2,
        kind,
        evicted,
    });
    capsule.closure.is_closure_complete = is_closure_complete;

    let opened = molten_core::fabric_observability::TimeTravelSession::open_exact_replay(capsule);
    let is_expected_ok = is_replay_complete && evicted == 0 && is_closure_complete;
    assert_eq!(opened.is_ok(), is_expected_ok);
    if let Err(issues) = opened {
        if !is_replay_complete {
            assert!(
                issues.contains(&molten_core::fabric_observability::CapsuleIssue::ExactReplayDeniedRedactedCapsule)
            );
        }
        if evicted > 0 {
            assert!(issues.iter().any(|i| matches!(
                i,
                molten_core::fabric_observability::CapsuleIssue::ExactReplayDeniedEvictedTurns { .. }
            )));
        }
    }

    let diag_auth = molten_core::fabric_observability::CapsuleSealAuthorization {
        requested_kind: kind,
        held_scope: molten_core::fabric_observability::CapsuleCaptureScope::DiagnosticOnly,
        capture_grant_generation: 5,
        current_grant_generation: 5,
        is_grant_revoked: false,
    };
    assert_eq!(molten_core::fabric_observability::authorize_capsule_seal(diag_auth).is_ok(), !is_replay_complete);
}

#[hegel::test(test_cases = 100, derandomize = true, database = None)]
fn hegel_time_travel_session_step_backstep_diff_and_first_divergence_are_deterministic(tc: hegel::TestCase) {
    let turn_count = tc.draw(hegel::generators::integers::<u64>().min_value(1).max_value(8));
    let capsule = build_hegel_capsule(&tc, HegelCapsuleSpec {
        turn_count,
        kind: molten_core::fabric_observability::CapsuleKind::ReplayComplete,
        evicted: 0,
    });
    let mut session = molten_core::fabric_observability::TimeTravelSession::open_exact_replay(capsule.clone())
        .expect("open exact replay");
    assert!(session.is_network_disabled());

    for step in 0..turn_count {
        let root_before = session.current_state_root().to_string();
        let entries_before = session.current_state_entries().clone();
        let turn = session.step_forward().expect("step forward");
        assert_eq!(turn.turn_index, step);
        assert_eq!(session.cursor(), step.saturating_add(1));

        let self_diff = session
            .diff_between(molten_core::fabric_observability::CursorRange {
                from_cursor: session.cursor(),
                to_cursor: session.cursor(),
            })
            .expect("self diff");
        assert!(self_diff.added.is_empty());
        assert!(self_diff.removed.is_empty());
        assert!(self_diff.changed.is_empty());

        let back = session.step_backward().expect("step backward");
        assert_eq!(back, step);
        assert_eq!(session.current_state_root(), root_before);
        assert_eq!(session.current_state_entries(), &entries_before);
        let _ = session.step_forward().expect("re-advance");
    }

    let target = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(turn_count));
    assert_eq!(session.jump_to_turn(target), Ok(target));
    if target == 0 {
        assert_eq!(session.current_state_root(), capsule.closure.starting_state_root);
    } else {
        let idx = usize::try_from(target.saturating_sub(1)).expect("idx");
        assert_eq!(session.current_state_root(), capsule.turns[idx].after_state_root);
    }

    let mut candidates: Vec<molten_core::fabric_observability::ReplayTurnOutcome> = capsule
        .turns
        .iter()
        .map(molten_core::fabric_observability::ReplayTurnOutcome::from_recorded_turn)
        .collect();
    assert_eq!(session.first_divergence(&candidates), None);

    let corrupt_idx =
        tc.draw(hegel::generators::integers::<usize>().min_value(0).max_value(candidates.len().saturating_sub(1)));
    for tail in candidates.iter_mut().skip(corrupt_idx) {
        tail.after_state_root = digest_of("corrupted-state-root");
        tail.state_entries_after.insert("counter".to_string(), b"corrupted".to_vec());
    }
    let div = session.first_divergence(&candidates).expect("planted divergence detected");
    assert_eq!(div.turn_index, u64::try_from(corrupt_idx).expect("turn idx"));
    assert_eq!(div.kind, molten_core::fabric_observability::TimeTravelDivergenceKind::StateRootMismatch);
    assert_eq!(div.first_diverging_key.as_deref(), Some("counter"));
}
