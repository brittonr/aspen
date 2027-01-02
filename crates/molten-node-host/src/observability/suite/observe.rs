#![cfg(test)]

use super::*;

fn b3(seed: u8) -> String {
    format!("blake3:{seed:064x}")
}

fn sample_flight_recorder() -> FlightRecorder {
    let mut start_state = std::collections::BTreeMap::new();
    start_state.insert(String::from("counter"), b"0".to_vec());
    let closure = make_complete_capsule_closure(b3(1), start_state, vec![b3(2)], vec![b3(3)], vec![b3(4)]);
    let mut recorder =
        FlightRecorder::new(4, closure, molten_core::fabric_observability::RedactionPolicy::strict_default());

    let mut after_t0 = std::collections::BTreeMap::new();
    after_t0.insert(String::from("counter"), b"1".to_vec());
    recorder.record_turn(molten_core::fabric_observability::CapsuleTurnRecord {
        turn_index: 0,
        turn_ref: b3(10),
        actor: String::from("actor:counter"),
        actor_incarnation_id: Some(String::from("inc-1")),
        actor_generation: Some(1),
        cause_kind: String::from("external"),
        causal_parent_ref: Some(b3(11)),
        before_state_root: b3(1),
        after_state_root: b3(12),
        state_entries_after: after_t0,
        effects: vec![make_capsule_effect(
            0,
            "kv-put",
            b"k=1".to_vec(),
            b"ok".to_vec(),
            EffectExportability::Exportable,
        )],
    });
    assert_eq!(recorder.retained_turns(), 1);
    assert_eq!(recorder.eviction_watermark().evicted_turn_count, 0);
    recorder
}

fn assert_diagnostic_scope_separated(
    recorder: &FlightRecorder,
    fence: &ObserveGrantFence,
    empty_dir: &std::path::Path,
) {
    let diag_grant = ObserveGrant {
        grant_id: String::from("g-diag"),
        scope: String::from(SCOPE_TRACE_CAPTURE_DIAGNOSTIC),
        generation: 1,
        expires_at_ms: 50_000,
    };
    assert!(matches!(
        recorder.seal_capsule(
            &CapsuleCaptureRequest {
                capsule_id: "cap-denied",
                requested_kind: molten_core::fabric_observability::CapsuleKind::ReplayComplete,
                grant: &diag_grant,
                now_ms: 1_000,
            },
            fence,
        ),
        Err(FlightRecorderError::Capsule(issues))
            if matches!(issues.as_slice(), [molten_core::fabric_observability::CapsuleIssue::UnauthorizedCaptureScope { .. }])
    ));
    let diag_capsule = recorder
        .seal_capsule(
            &CapsuleCaptureRequest {
                capsule_id: "cap-diag",
                requested_kind: molten_core::fabric_observability::CapsuleKind::DiagnosticRedacted,
                grant: &diag_grant,
                now_ms: 1_000,
            },
            fence,
        )
        .expect("seal diagnostic");
    assert!(matches!(
        open_offline_time_travel_in_empty_root(diag_capsule, empty_dir),
        Err(FlightRecorderError::Capsule(issues))
            if issues.contains(&molten_core::fabric_observability::CapsuleIssue::ExactReplayDeniedRedactedCapsule)
    ));
}

fn assert_replay_capsule_and_revocation(
    recorder: &FlightRecorder,
    fence: &ObserveGrantFence,
    empty_dir: &std::path::Path,
) {
    let replay_grant = ObserveGrant {
        grant_id: String::from("g-replay"),
        scope: String::from(SCOPE_TRACE_CAPTURE_REPLAY_COMPLETE),
        generation: 1,
        expires_at_ms: 50_000,
    };
    let sealed = recorder
        .seal_capsule(
            &CapsuleCaptureRequest {
                capsule_id: "cap-replay-1",
                requested_kind: molten_core::fabric_observability::CapsuleKind::ReplayComplete,
                grant: &replay_grant,
                now_ms: 1_000,
            },
            fence,
        )
        .expect("seal replay complete");
    let roundtrip = decode_capsule_text(&encode_capsule_text(&sealed)).expect("decode capsule");
    assert_eq!(roundtrip, sealed);

    let mut session = open_offline_time_travel_in_empty_root(roundtrip, empty_dir).expect("open offline replay");
    assert!(session.is_network_disabled());
    assert_eq!(session.step_forward().expect("step 0").turn_index, 0);
    let diff = session.diff_current_turn().expect("diff");
    assert_eq!(diff.added.len() + diff.removed.len() + diff.changed.len(), 1);

    let mut bad_outcome = molten_core::fabric_observability::ReplayTurnOutcome::from_recorded_turn(&sealed.turns[0]);
    bad_outcome.after_state_root = b3(99);
    bad_outcome.state_entries_after.insert(String::from("counter"), b"999".to_vec());
    let div = session.first_divergence(&[bad_outcome]).expect("divergence");
    assert_eq!(div.turn_index, 0);
    assert_eq!(div.kind, molten_core::fabric_observability::TimeTravelDivergenceKind::StateRootMismatch);
    assert_eq!(div.first_diverging_key.as_deref(), Some("counter"));

    let _ = fence.revoke_grant("g-replay");
    assert!(matches!(
        recorder.seal_capsule(
            &CapsuleCaptureRequest {
                capsule_id: "cap-after-revoke",
                requested_kind: molten_core::fabric_observability::CapsuleKind::ReplayComplete,
                grant: &replay_grant,
                now_ms: 1_500,
            },
            fence,
        ),
        Err(FlightRecorderError::Capsule(issues))
            if matches!(issues.as_slice(), [molten_core::fabric_observability::CapsuleIssue::GrantRevokedAtSeal { .. }])
    ));
}

// r[verify molten.operator_workflow.live_tui_and_time_travel_debugger]
#[test]
fn observe_stream_revocation_with_queued_frames_emits_zero_subsequent_releases_and_evicts_slow_watchers() {
    let fence = ObserveGrantFence::new(1);
    let mut hub = ObserveStreamHub::new(fence.clone());
    let watch_kind = ObserveStreamKind::DataspaceWatch {
        pattern: String::from("orders/*"),
    };

    let wrong_scope = ObserveGrant {
        grant_id: String::from("g-wrong"),
        scope: String::from(SCOPE_CLUSTER_TOP),
        generation: 1,
        expires_at_ms: 50_000,
    };
    assert!(matches!(
        hub.subscribe(watch_kind.clone(), Some(&wrong_scope), ObserveSubscribeOptions {
            now_ms: 1_000,
            max_frames: 4,
        }),
        Err(ObserveStreamError::UnauthorizedScope { .. })
    ));

    let good_grant = ObserveGrant {
        grant_id: String::from("g-watch-1"),
        scope: String::from(SCOPE_DATASPACE_WATCH),
        generation: 1,
        expires_at_ms: 50_000,
    };
    let sub_id = hub
        .subscribe(watch_kind.clone(), Some(&good_grant), ObserveSubscribeOptions {
            now_ms: 1_000,
            max_frames: 3,
        })
        .expect("subscribe");
    let _ = hub.publish(&watch_kind, "evt-1", 1_100);
    let _ = hub.publish(&watch_kind, "evt-2", 1_200);
    assert_eq!(hub.queued_len(sub_id), 2);

    // Revoke grant WHILE two observations are ALREADY buffered in the send queue!
    let _ = fence.revoke_grant("g-watch-1");
    assert!(matches!(
        hub.release_next_frame(FrameReleaseInput {
            subscriber_id: sub_id,
            now_ms: 1_300,
        }),
        Err(ObserveStreamError::GrantRevoked { .. })
    ));
    assert_eq!(hub.queued_len(sub_id), 0);
    assert_eq!(
        hub.release_next_frame(FrameReleaseInput {
            subscriber_id: sub_id,
            now_ms: 1_400,
        }),
        Err(ObserveStreamError::StreamTerminated)
    );

    let new_gen = fence.current_generation();
    let slow_grant = ObserveGrant {
        grant_id: String::from("g-top-slow"),
        scope: String::from(SCOPE_CLUSTER_TOP),
        generation: new_gen,
        expires_at_ms: 50_000,
    };
    let slow_sub = hub
        .subscribe(ObserveStreamKind::ClusterTop, Some(&slow_grant), ObserveSubscribeOptions {
            now_ms: 1_500,
            max_frames: 2,
        })
        .expect("subscribe slow");
    let _ = hub.publish(&ObserveStreamKind::ClusterTop, "top-1", 1_600);
    let _ = hub.publish(&ObserveStreamKind::ClusterTop, "top-2", 1_700);
    let evicted = hub.publish(&ObserveStreamKind::ClusterTop, "top-3", 1_800);
    assert_eq!(evicted.evicted_subscriber_ids, vec![slow_sub]);
    assert!(matches!(
        hub.release_next_frame(FrameReleaseInput {
            subscriber_id: slow_sub,
            now_ms: 1_900,
        }),
        Err(ObserveStreamError::SlowWatcherEvicted { .. })
    ));
}

// r[verify molten.runtime_spine.causal_index_and_live_capsule_capture]
// r[verify molten.operator_workflow.live_tui_and_time_travel_debugger]
#[test]
fn flight_recorder_fences_seal_separates_scopes_and_replays_in_empty_root_with_first_divergence() {
    let fence = ObserveGrantFence::new(1);
    let recorder = sample_flight_recorder();

    let empty_dir = std::env::temp_dir().join(format!("molten-empty-replay-root-{}", std::process::id()));
    if let Err(err) = std::fs::remove_dir_all(&empty_dir) {
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound, "cleanup pre-existing empty root: {err}");
    }
    std::fs::create_dir_all(&empty_dir).expect("create empty root");

    assert_diagnostic_scope_separated(&recorder, &fence, &empty_dir);
    assert_replay_capsule_and_revocation(&recorder, &fence, &empty_dir);

    std::fs::remove_dir_all(&empty_dir).expect("cleanup empty root");
}
