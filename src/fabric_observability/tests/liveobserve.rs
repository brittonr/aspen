//! Live `ObserveStreamHub` revocation-with-queued-frames, slow-watcher eviction, scope denials,
//! and `FlightRecorder` empty-root offline time-travel replay tests for C6.
// r[verify molten.runtime_spine.causal_index_and_live_capsule_capture]
// r[verify molten.operator_workflow.live_tui_and_time_travel_debugger]

fn b3(seed: u8) -> String {
    format!("blake3:{seed:064x}")
}

fn assert_unauthorized_observe_denials(
    hub: &mut molten_node_host::observability::ObserveStreamHub,
    watch_only: &molten_node_host::observability::ObserveGrant,
) {
    let opts = molten_node_host::observability::ObserveSubscribeOptions {
        now_ms: 1_000,
        max_frames: 4,
    };
    assert!(matches!(
        hub.subscribe(molten_node_host::observability::ObserveStreamKind::ClusterTop, None, opts),
        Err(molten_node_host::observability::ObserveStreamError::MissingGrant)
    ));
    assert!(matches!(
        hub.subscribe(molten_node_host::observability::ObserveStreamKind::ClusterTop, Some(watch_only), opts),
        Err(molten_node_host::observability::ObserveStreamError::UnauthorizedScope { .. })
    ));
    assert!(matches!(
        hub.subscribe(
            molten_node_host::observability::ObserveStreamKind::ActorInspect {
                actor_id: "actor:orders".to_string(),
            },
            Some(watch_only),
            opts,
        ),
        Err(molten_node_host::observability::ObserveStreamError::UnauthorizedScope { .. })
    ));
    let expired = molten_node_host::observability::ObserveGrant {
        grant_id: "g-inspect-expired".to_string(),
        scope: molten_node_host::observability::SCOPE_ACTOR_INSPECT.to_string(),
        generation: 1,
        expires_at_ms: 900,
    };
    assert!(matches!(
        hub.subscribe(
            molten_node_host::observability::ObserveStreamKind::ActorInspect {
                actor_id: "actor:orders".to_string(),
            },
            Some(&expired),
            opts,
        ),
        Err(molten_node_host::observability::ObserveStreamError::GrantExpired { .. })
    ));
}

#[test]
fn live_observe_stream_revocation_with_queued_frames_and_slow_watcher_eviction() {
    let fence = molten_node_host::observability::ObserveGrantFence::new(1);
    let mut hub = molten_node_host::observability::ObserveStreamHub::new(fence.clone());
    let watch_kind = molten_node_host::observability::ObserveStreamKind::DataspaceWatch {
        pattern: "orders/*".to_string(),
    };
    let watch_only = molten_node_host::observability::ObserveGrant {
        grant_id: "g-watch".to_string(),
        scope: molten_node_host::observability::SCOPE_DATASPACE_WATCH.to_string(),
        generation: 1,
        expires_at_ms: 50_000,
    };
    assert_unauthorized_observe_denials(&mut hub, &watch_only);

    let watch_opts = molten_node_host::observability::ObserveSubscribeOptions {
        now_ms: 1_000,
        max_frames: 8,
    };
    let sub_id = hub.subscribe(watch_kind.clone(), Some(&watch_only), watch_opts).expect("subscribe watch");
    let _ = hub.publish(&watch_kind, "orders/1 asserted", 1_100);
    let _ = hub.publish(&watch_kind, "orders/2 asserted", 1_200);
    let _ = hub.publish(&watch_kind, "orders/3 asserted", 1_300);
    assert_eq!(hub.queued_len(sub_id), 3);

    let req = |now_ms| molten_node_host::observability::FrameReleaseInput {
        subscriber_id: sub_id,
        now_ms,
    };
    let first = hub.release_next_frame(req(1_350)).expect("first frame before revocation");
    assert_eq!(first.expect("frame present").payload, "orders/1 asserted");
    assert_eq!(hub.queued_len(sub_id), 2);

    // Revoke while 2 observations are ALREADY queued -> zero subsequent releases!
    let _ = fence.revoke_grant("g-watch");
    assert!(matches!(
        hub.release_next_frame(req(1_400)),
        Err(molten_node_host::observability::ObserveStreamError::GrantRevoked { .. })
    ));
    assert_eq!(hub.queued_len(sub_id), 0);
    assert_eq!(
        hub.release_next_frame(req(1_500)),
        Err(molten_node_host::observability::ObserveStreamError::StreamTerminated)
    );

    let top_grant = |id: &str| molten_node_host::observability::ObserveGrant {
        grant_id: id.to_string(),
        scope: molten_node_host::observability::SCOPE_CLUSTER_TOP.to_string(),
        generation: fence.current_generation(),
        expires_at_ms: 50_000,
    };
    let (slow_grant, fast_grant) = (top_grant("g-slow"), top_grant("g-fast"));
    let opts_at_1600 = |max_frames| molten_node_host::observability::ObserveSubscribeOptions {
        now_ms: 1_600,
        max_frames,
    };
    let slow_sub = hub
        .subscribe(molten_node_host::observability::ObserveStreamKind::ClusterTop, Some(&slow_grant), opts_at_1600(2))
        .expect("slow sub");
    let fast_sub = hub
        .subscribe(molten_node_host::observability::ObserveStreamKind::ClusterTop, Some(&fast_grant), opts_at_1600(8))
        .expect("fast sub");
    let _ = hub.publish(&molten_node_host::observability::ObserveStreamKind::ClusterTop, "tick-1", 1_700);
    let _ = hub.publish(&molten_node_host::observability::ObserveStreamKind::ClusterTop, "tick-2", 1_800);
    let evict = hub.publish(&molten_node_host::observability::ObserveStreamKind::ClusterTop, "tick-3", 1_900);
    assert_eq!(evict.evicted_subscriber_ids, vec![slow_sub]);
    let at_1950 = |subscriber_id| molten_node_host::observability::FrameReleaseInput {
        subscriber_id,
        now_ms: 1_950,
    };
    assert!(matches!(
        hub.release_next_frame(at_1950(slow_sub)),
        Err(molten_node_host::observability::ObserveStreamError::SlowWatcherEvicted { .. })
    ));
    let fast_frame = hub.release_next_frame(at_1950(fast_sub)).expect("healthy sibling unaffected");
    assert_eq!(fast_frame.expect("fast frame").payload, "tick-1");
}

fn build_three_turn_recorder() -> molten_node_host::observability::FlightRecorder {
    let mut start_state = std::collections::BTreeMap::new();
    start_state.insert("balance".to_string(), b"100".to_vec());
    debug_assert!(start_state.contains_key("balance"));
    debug_assert_eq!(start_state.len(), 1);
    let closure = molten_node_host::observability::make_complete_capsule_closure(
        b3(1),
        start_state,
        vec![b3(2)],
        vec![b3(3)],
        vec![b3(4)],
    );
    let mut recorder = molten_node_host::observability::FlightRecorder::new(
        8,
        closure,
        molten_core::fabric_observability::RedactionPolicy::strict_default(),
    );
    for idx in 0_u64..3 {
        let mut after = std::collections::BTreeMap::new();
        after.insert("balance".to_string(), format!("{}", 100 + (idx + 1) * 10).into_bytes());
        after.insert(format!("tx-{idx}"), b"settled".to_vec());
        let byte_idx = u8::try_from(idx).expect("idx");
        recorder.record_turn(molten_core::fabric_observability::CapsuleTurnRecord {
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
            effects: vec![molten_node_host::observability::make_capsule_effect(
                0,
                "state.put",
                b"balance".to_vec(),
                b"ok".to_vec(),
                molten_node_host::observability::EffectExportability::Exportable,
            )],
        });
    }
    recorder
}

#[test]
fn live_flight_recorder_scope_separation_revocation_seal_and_empty_root_offline_replay() {
    let fence = molten_node_host::observability::ObserveGrantFence::new(1);
    let recorder = build_three_turn_recorder();
    let diag_grant = molten_node_host::observability::ObserveGrant {
        grant_id: "g-diag-only".to_string(),
        scope: molten_node_host::observability::SCOPE_TRACE_CAPTURE_DIAGNOSTIC.to_string(),
        generation: 1,
        expires_at_ms: 50_000,
    };
    assert!(matches!(
        recorder.seal_capsule(
            &molten_node_host::observability::CapsuleCaptureRequest {
                capsule_id: "cap-denied-replay",
                requested_kind: molten_core::fabric_observability::CapsuleKind::ReplayComplete,
                grant: &diag_grant,
                now_ms: 1_000,
            },
            &fence,
        ),
        Err(molten_node_host::observability::FlightRecorderError::Capsule(issues))
            if matches!(issues.as_slice(), [molten_core::fabric_observability::CapsuleIssue::UnauthorizedCaptureScope { .. }])
    ));
    let diag_capsule = recorder
        .seal_capsule(
            &molten_node_host::observability::CapsuleCaptureRequest {
                capsule_id: "cap-diag-ok",
                requested_kind: molten_core::fabric_observability::CapsuleKind::DiagnosticRedacted,
                grant: &diag_grant,
                now_ms: 1_000,
            },
            &fence,
        )
        .expect("diagnostic capture succeeds");

    let replay_grant = molten_node_host::observability::ObserveGrant {
        grant_id: "g-replay-full".to_string(),
        scope: molten_node_host::observability::SCOPE_TRACE_CAPTURE_REPLAY_COMPLETE.to_string(),
        generation: 1,
        expires_at_ms: 50_000,
    };
    let sealed = recorder
        .seal_capsule(
            &molten_node_host::observability::CapsuleCaptureRequest {
                capsule_id: "cap-replay-live",
                requested_kind: molten_core::fabric_observability::CapsuleKind::ReplayComplete,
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
            &molten_node_host::observability::CapsuleCaptureRequest {
                capsule_id: "cap-after-revoke",
                requested_kind: molten_core::fabric_observability::CapsuleKind::ReplayComplete,
                grant: &replay_grant,
                now_ms: 1_500,
            },
            &fence,
        ),
        Err(molten_node_host::observability::FlightRecorderError::Capsule(issues))
            if matches!(issues.as_slice(), [molten_core::fabric_observability::CapsuleIssue::GrantRevokedAtSeal { .. }])
    ));
}

fn assert_empty_root_replay_and_refusals(
    sealed: &molten_core::fabric_observability::FlightCapsule,
    diag_capsule: molten_core::fabric_observability::FlightCapsule,
) {
    let empty_root = tempfile::tempdir().expect("empty state root tempdir");
    let capsule_dir = tempfile::tempdir().expect("capsule file dir");
    let capsule_path = capsule_dir.path().join("capture.capsule");
    std::fs::write(&capsule_path, molten_node_host::observability::encode_capsule_text(sealed))
        .expect("persist capsule");
    let decoded =
        molten_node_host::observability::decode_capsule_text(&std::fs::read_to_string(&capsule_path).expect("read"))
            .expect("decode");
    assert_eq!(&decoded, sealed);

    assert!(matches!(
        molten_node_host::observability::open_offline_time_travel_in_empty_root(diag_capsule, empty_root.path()),
        Err(molten_node_host::observability::FlightRecorderError::Capsule(issues)) if issues.contains(&molten_core::fabric_observability::CapsuleIssue::ExactReplayDeniedRedactedCapsule)
    ));
    let mut evicted = decoded.clone();
    evicted.eviction_watermark.evicted_turn_count = 2;
    assert!(matches!(
        molten_node_host::observability::open_offline_time_travel_in_empty_root(evicted, empty_root.path()),
        Err(molten_node_host::observability::FlightRecorderError::Capsule(issues))
            if issues.iter().any(|i| matches!(i, molten_core::fabric_observability::CapsuleIssue::ExactReplayDeniedEvictedTurns { .. }))
    ));
    assert!(matches!(
        molten_node_host::observability::open_offline_time_travel_in_empty_root(decoded.clone(), capsule_dir.path()),
        Err(molten_node_host::observability::FlightRecorderError::NonEmptyReplayRoot(_))
    ));

    let mut session =
        molten_node_host::observability::open_offline_time_travel_in_empty_root(decoded, empty_root.path())
            .expect("open offline");
    assert!(session.is_network_disabled());
    assert_eq!(session.step_forward().expect("turn 0").turn_index, 0);
    assert_eq!(session.step_forward().expect("turn 1").turn_index, 1);
    assert_eq!(session.step_backward().expect("back to 1"), 1);
    assert_eq!(session.step_forward().expect("re-step 1").turn_index, 1);
    assert_eq!(session.step_forward().expect("turn 2").turn_index, 2);

    let mut outcomes: Vec<molten_core::fabric_observability::ReplayTurnOutcome> = sealed
        .turns
        .iter()
        .map(molten_core::fabric_observability::ReplayTurnOutcome::from_recorded_turn)
        .collect();
    assert_eq!(session.first_divergence(&outcomes), None);
    outcomes[2].after_state_root = b3(0xfe);
    outcomes[2].state_entries_after.insert("balance".to_string(), b"9999".to_vec());
    let div = session.first_divergence(&outcomes).expect("injected divergence at turn 2");
    assert_eq!(div.turn_index, 2);
    assert_eq!(div.kind, molten_core::fabric_observability::TimeTravelDivergenceKind::StateRootMismatch);
    assert_eq!(div.first_diverging_key.as_deref(), Some("balance"));
}
