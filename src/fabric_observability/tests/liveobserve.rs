//! Live `ObserveStreamHub` revocation-with-queued-frames, slow-watcher eviction, scope denials,
//! and `FlightRecorder` empty-root offline time-travel replay tests for C6.
// r[verify molten.runtime_spine.causal_index_and_live_capsule_capture]
// r[verify molten.operator_workflow.live_tui_and_time_travel_debugger]

use std::collections::BTreeMap;

use molten_core::fabric_observability::CapsuleIssue;
use molten_core::fabric_observability::CapsuleKind;
use molten_core::fabric_observability::CapsuleTurnRecord;
use molten_core::fabric_observability::RedactionPolicy;
use molten_core::fabric_observability::ReplayTurnOutcome;
use molten_core::fabric_observability::TimeTravelDivergenceKind;
use molten_node_host::observability::CapsuleCaptureRequest;
use molten_node_host::observability::FlightRecorder;
use molten_node_host::observability::FlightRecorderError;
use molten_node_host::observability::ObserveGrant;
use molten_node_host::observability::ObserveGrantFence;
use molten_node_host::observability::ObserveStreamError;
use molten_node_host::observability::ObserveStreamHub;
use molten_node_host::observability::ObserveStreamKind;
use molten_node_host::observability::SCOPE_ACTOR_INSPECT;
use molten_node_host::observability::SCOPE_CLUSTER_TOP;
use molten_node_host::observability::SCOPE_DATASPACE_WATCH;
use molten_node_host::observability::SCOPE_TRACE_CAPTURE_DIAGNOSTIC;
use molten_node_host::observability::SCOPE_TRACE_CAPTURE_REPLAY_COMPLETE;
use molten_node_host::observability::decode_capsule_text;
use molten_node_host::observability::encode_capsule_text;
use molten_node_host::observability::make_capsule_effect;
use molten_node_host::observability::make_complete_capsule_closure;
use molten_node_host::observability::open_offline_time_travel_in_empty_root;

fn b3(seed: u8) -> String {
    format!("blake3:{seed:064x}")
}

fn assert_unauthorized_observe_denials(hub: &mut ObserveStreamHub, watch_only: &ObserveGrant) {
    assert!(matches!(
        hub.subscribe(ObserveStreamKind::ClusterTop, None, 1_000, 4),
        Err(ObserveStreamError::MissingGrant)
    ));
    assert!(matches!(
        hub.subscribe(ObserveStreamKind::ClusterTop, Some(watch_only), 1_000, 4),
        Err(ObserveStreamError::UnauthorizedScope { .. })
    ));
    assert!(matches!(
        hub.subscribe(
            ObserveStreamKind::ActorInspect {
                actor_id: "actor:orders".to_string(),
            },
            Some(watch_only),
            1_000,
            4,
        ),
        Err(ObserveStreamError::UnauthorizedScope { .. })
    ));
    let expired = ObserveGrant {
        grant_id: "g-inspect-expired".to_string(),
        scope: SCOPE_ACTOR_INSPECT.to_string(),
        generation: 1,
        expires_at_ms: 900,
    };
    assert!(matches!(
        hub.subscribe(
            ObserveStreamKind::ActorInspect {
                actor_id: "actor:orders".to_string(),
            },
            Some(&expired),
            1_000,
            4,
        ),
        Err(ObserveStreamError::GrantExpired { .. })
    ));
}

#[test]
fn live_observe_stream_revocation_with_queued_frames_and_slow_watcher_eviction() {
    let fence = ObserveGrantFence::new(1);
    let mut hub = ObserveStreamHub::new(fence.clone());
    let watch_kind = ObserveStreamKind::DataspaceWatch {
        pattern: "orders/*".to_string(),
    };
    let watch_only = ObserveGrant {
        grant_id: "g-watch".to_string(),
        scope: SCOPE_DATASPACE_WATCH.to_string(),
        generation: 1,
        expires_at_ms: 50_000,
    };
    assert_unauthorized_observe_denials(&mut hub, &watch_only);

    let sub_id = hub.subscribe(watch_kind.clone(), Some(&watch_only), 1_000, 8).expect("subscribe watch");
    let _ = hub.publish(&watch_kind, "orders/1 asserted", 1_100);
    let _ = hub.publish(&watch_kind, "orders/2 asserted", 1_200);
    let _ = hub.publish(&watch_kind, "orders/3 asserted", 1_300);
    assert_eq!(hub.queued_len(sub_id), 3);

    let first = hub.release_next_frame(sub_id, 1_350).expect("first frame before revocation");
    assert_eq!(first.expect("frame present").payload, "orders/1 asserted");
    assert_eq!(hub.queued_len(sub_id), 2);

    // Revoke while 2 observations are ALREADY queued -> zero subsequent releases!
    let _ = fence.revoke_grant("g-watch");
    assert!(matches!(hub.release_next_frame(sub_id, 1_400), Err(ObserveStreamError::GrantRevoked { .. })));
    assert_eq!(hub.queued_len(sub_id), 0);
    assert_eq!(hub.release_next_frame(sub_id, 1_500), Err(ObserveStreamError::StreamTerminated));

    let gen_now = fence.current_generation();
    let slow_grant = ObserveGrant {
        grant_id: "g-slow".to_string(),
        scope: SCOPE_CLUSTER_TOP.to_string(),
        generation: gen_now,
        expires_at_ms: 50_000,
    };
    let fast_grant = ObserveGrant {
        grant_id: "g-fast".to_string(),
        scope: SCOPE_CLUSTER_TOP.to_string(),
        generation: gen_now,
        expires_at_ms: 50_000,
    };
    let slow_sub = hub.subscribe(ObserveStreamKind::ClusterTop, Some(&slow_grant), 1_600, 2).expect("slow sub");
    let fast_sub = hub.subscribe(ObserveStreamKind::ClusterTop, Some(&fast_grant), 1_600, 8).expect("fast sub");
    let _ = hub.publish(&ObserveStreamKind::ClusterTop, "tick-1", 1_700);
    let _ = hub.publish(&ObserveStreamKind::ClusterTop, "tick-2", 1_800);
    let evict = hub.publish(&ObserveStreamKind::ClusterTop, "tick-3", 1_900);
    assert_eq!(evict.evicted_subscriber_ids, vec![slow_sub]);
    assert!(matches!(
        hub.release_next_frame(slow_sub, 1_950),
        Err(ObserveStreamError::SlowWatcherEvicted { .. })
    ));
    let fast_frame = hub.release_next_frame(fast_sub, 1_950).expect("healthy sibling unaffected");
    assert_eq!(fast_frame.expect("fast frame").payload, "tick-1");
}

fn build_three_turn_recorder() -> FlightRecorder {
    let mut start_state = BTreeMap::new();
    start_state.insert("balance".to_string(), b"100".to_vec());
    let closure = make_complete_capsule_closure(b3(1), start_state, vec![b3(2)], vec![b3(3)], vec![b3(4)]);
    let mut recorder = FlightRecorder::new(8, closure, RedactionPolicy::strict_default());
    for idx in 0_u64..3 {
        let mut after = BTreeMap::new();
        after.insert("balance".to_string(), format!("{}", 100 + (idx + 1) * 10).into_bytes());
        after.insert(format!("tx-{idx}"), b"settled".to_vec());
        let byte_idx = u8::try_from(idx).expect("idx");
        recorder.record_turn(CapsuleTurnRecord {
            turn_index: idx,
            turn_ref: b3(10 + byte_idx),
            actor: "actor:vault".to_string(),
            actor_incarnation_id: Some("inc-vault-1".to_string()),
            actor_generation: Some(1),
            cause_kind: "external-rpc".to_string(),
            causal_parent_ref: Some(b3(20 + byte_idx)),
            before_state_root: if idx == 0 { b3(1) } else { b3(30 + byte_idx - 1) },
            after_state_root: b3(30 + byte_idx),
            state_entries_after: after,
            effects: vec![make_capsule_effect(
                0,
                "state.put",
                b"balance".to_vec(),
                b"ok".to_vec(),
                false,
            )],
        });
    }
    recorder
}

#[test]
fn live_flight_recorder_scope_separation_revocation_seal_and_empty_root_offline_replay() {
    let fence = ObserveGrantFence::new(1);
    let recorder = build_three_turn_recorder();
    let diag_grant = ObserveGrant {
        grant_id: "g-diag-only".to_string(),
        scope: SCOPE_TRACE_CAPTURE_DIAGNOSTIC.to_string(),
        generation: 1,
        expires_at_ms: 50_000,
    };
    assert!(matches!(
        recorder.seal_capsule(
            &CapsuleCaptureRequest {
                capsule_id: "cap-denied-replay",
                requested_kind: CapsuleKind::ReplayComplete,
                grant: &diag_grant,
                now_ms: 1_000,
            },
            &fence,
        ),
        Err(FlightRecorderError::Capsule(issues))
            if matches!(issues.as_slice(), [CapsuleIssue::UnauthorizedCaptureScope { .. }])
    ));
    let diag_capsule = recorder
        .seal_capsule(
            &CapsuleCaptureRequest {
                capsule_id: "cap-diag-ok",
                requested_kind: CapsuleKind::DiagnosticRedacted,
                grant: &diag_grant,
                now_ms: 1_000,
            },
            &fence,
        )
        .expect("diagnostic capture succeeds");

    let replay_grant = ObserveGrant {
        grant_id: "g-replay-full".to_string(),
        scope: SCOPE_TRACE_CAPTURE_REPLAY_COMPLETE.to_string(),
        generation: 1,
        expires_at_ms: 50_000,
    };
    let sealed = recorder
        .seal_capsule(
            &CapsuleCaptureRequest {
                capsule_id: "cap-replay-live",
                requested_kind: CapsuleKind::ReplayComplete,
                grant: &replay_grant,
                now_ms: 1_000,
            },
            &fence,
        )
        .expect("seal ReplayComplete");
    assert_empty_root_replay_and_refusals(&sealed, diag_capsule);

    let _ = fence.revoke_grant("g-replay-full");
    assert!(matches!(
        recorder.seal_capsule(
            &CapsuleCaptureRequest {
                capsule_id: "cap-after-revoke",
                requested_kind: CapsuleKind::ReplayComplete,
                grant: &replay_grant,
                now_ms: 1_500,
            },
            &fence,
        ),
        Err(FlightRecorderError::Capsule(issues))
            if matches!(issues.as_slice(), [CapsuleIssue::GrantRevokedAtSeal { .. }])
    ));
}

fn assert_empty_root_replay_and_refusals(
    sealed: &molten_core::fabric_observability::FlightCapsule,
    diag_capsule: molten_core::fabric_observability::FlightCapsule,
) {
    let empty_root = tempfile::tempdir().expect("empty state root tempdir");
    let capsule_dir = tempfile::tempdir().expect("capsule file dir");
    let capsule_path = capsule_dir.path().join("capture.capsule");
    std::fs::write(&capsule_path, encode_capsule_text(sealed)).expect("persist capsule");
    let decoded = decode_capsule_text(&std::fs::read_to_string(&capsule_path).expect("read")).expect("decode");
    assert_eq!(&decoded, sealed);

    assert!(matches!(
        open_offline_time_travel_in_empty_root(diag_capsule, empty_root.path()),
        Err(FlightRecorderError::Capsule(issues)) if issues.contains(&CapsuleIssue::ExactReplayDeniedRedactedCapsule)
    ));
    let mut evicted = decoded.clone();
    evicted.eviction_watermark.evicted_turn_count = 2;
    assert!(matches!(
        open_offline_time_travel_in_empty_root(evicted, empty_root.path()),
        Err(FlightRecorderError::Capsule(issues))
            if issues.iter().any(|i| matches!(i, CapsuleIssue::ExactReplayDeniedEvictedTurns { .. }))
    ));
    assert!(matches!(
        open_offline_time_travel_in_empty_root(decoded.clone(), capsule_dir.path()),
        Err(FlightRecorderError::NonEmptyReplayRoot(_))
    ));

    let mut session = open_offline_time_travel_in_empty_root(decoded, empty_root.path()).expect("open offline");
    assert!(session.is_network_disabled());
    assert_eq!(session.step_forward().expect("turn 0").turn_index, 0);
    assert_eq!(session.step_forward().expect("turn 1").turn_index, 1);
    assert_eq!(session.step_backward().expect("back to 1"), 1);
    assert_eq!(session.step_forward().expect("re-step 1").turn_index, 1);
    assert_eq!(session.step_forward().expect("turn 2").turn_index, 2);

    let mut outcomes: Vec<ReplayTurnOutcome> = sealed.turns.iter().map(ReplayTurnOutcome::from_recorded_turn).collect();
    assert_eq!(session.first_divergence(&outcomes), None);
    outcomes[2].after_state_root = b3(0xfe);
    outcomes[2].state_entries_after.insert("balance".to_string(), b"9999".to_vec());
    let div = session.first_divergence(&outcomes).expect("injected divergence at turn 2");
    assert_eq!(div.turn_index, 2);
    assert_eq!(div.kind, TimeTravelDivergenceKind::StateRootMismatch);
    assert_eq!(div.first_diverging_key.as_deref(), Some("balance"));
}
