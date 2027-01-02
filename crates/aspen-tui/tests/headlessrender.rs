#![forbid(unsafe_code)]

//! Headless deterministic render tests for `aspen-tui` covering `ScreenBuffer`,
//! `ClusterTopView`, `DataspaceWatchView`, `ActorInspectView`, and interactive `TraceDebugView`
//! (including fail-closed refusal on `DiagnosticRedacted` and evicted-watermark capsules).
// r[verify molten.operator_workflow.live_tui_and_time_travel_debugger]

fn digest(seed: u8) -> String {
    format!("blake3:{seed:064x}")
}

fn build_sample_recorder() -> molten_node_host::observability::FlightRecorder {
    let mut start_state = std::collections::BTreeMap::new();
    start_state.insert(String::from("counter"), b"0".to_vec());
    let closure = molten_node_host::observability::make_complete_capsule_closure(
        digest(1),
        start_state,
        vec![digest(2)],
        vec![digest(3)],
        vec![digest(4)],
    );
    let mut recorder = molten_node_host::observability::FlightRecorder::new(
        8,
        closure,
        molten_core::fabric_observability::RedactionPolicy::strict_default(),
    );

    let mut after_t0 = std::collections::BTreeMap::new();
    after_t0.insert(String::from("counter"), b"1".to_vec());
    after_t0.insert(String::from("status"), b"warm".to_vec());
    assert_eq!(after_t0.len(), 2);
    recorder.record_turn(molten_core::fabric_observability::CapsuleTurnRecord {
        turn_index: 0,
        turn_ref: digest(10),
        actor: String::from("actor:counter"),
        actor_incarnation_id: Some(String::from("inc-01")),
        actor_generation: Some(1),
        cause_kind: String::from("external-rpc"),
        causal_parent_ref: Some(digest(11)),
        before_state_root: digest(1),
        after_state_root: digest(12),
        state_entries_after: after_t0,
        effects: vec![molten_node_host::observability::make_capsule_effect(
            0,
            "state.put",
            b"counter=1".to_vec(),
            b"ok".to_vec(),
            molten_node_host::observability::EffectExportability::Exportable,
        )],
    });

    let mut after_t1 = std::collections::BTreeMap::new();
    after_t1.insert(String::from("counter"), b"2".to_vec());
    assert_eq!(after_t1.len(), 1);
    recorder.record_turn(molten_core::fabric_observability::CapsuleTurnRecord {
        turn_index: 1,
        turn_ref: digest(20),
        actor: String::from("actor:counter"),
        actor_incarnation_id: Some(String::from("inc-01")),
        actor_generation: Some(1),
        cause_kind: String::from("timer"),
        causal_parent_ref: Some(digest(10)),
        before_state_root: digest(12),
        after_state_root: digest(22),
        state_entries_after: after_t1,
        effects: vec![molten_node_host::observability::make_capsule_effect(
            1,
            "state.delete",
            b"status".to_vec(),
            b"true".to_vec(),
            molten_node_host::observability::EffectExportability::Exportable,
        )],
    });

    recorder
}

fn seal_capsule(
    kind: molten_core::fabric_observability::CapsuleKind,
) -> Result<molten_core::fabric_observability::FlightCapsule, String> {
    let fence = molten_node_host::observability::ObserveGrantFence::new(1);
    let recorder = build_sample_recorder();
    let scope = match kind {
        molten_core::fabric_observability::CapsuleKind::DiagnosticRedacted => {
            molten_node_host::observability::SCOPE_TRACE_CAPTURE_DIAGNOSTIC
        }
        molten_core::fabric_observability::CapsuleKind::ReplayComplete => {
            molten_node_host::observability::SCOPE_TRACE_CAPTURE_REPLAY_COMPLETE
        }
    };
    let grant = molten_node_host::observability::ObserveGrant {
        grant_id: String::from("grant-cap-1"),
        scope: String::from(scope),
        generation: 1,
        expires_at_ms: 100_000,
    };
    let request = molten_node_host::observability::CapsuleCaptureRequest {
        capsule_id: "cap-counter-001",
        requested_kind: kind,
        grant: &grant,
        now_ms: 1_000,
    };
    assert_eq!(grant.generation, 1);
    assert!(request.now_ms < grant.expires_at_ms);
    recorder.seal_capsule(&request, &fence).map_err(|err| format!("{err:?}"))
}

#[test]
fn cluster_top_and_actor_inspect_render_deterministically_with_ansi_flush() {
    let mut top = aspen_tui::views::vitals::ClusterTopView::new();
    top.set_ebpf_state(molten_node_host::observability::EbpfStreamState::Connected { generation: 1 });
    top.upsert_node(molten_node_host::observability::MetricsSnapshot {
        node_id: String::from("node-alpha"),
        raft_term: 7,
        raft_commit_index: 128,
        raft_role: molten_node_host::observability::RaftRoleMetric::Leader,
        peers_healthy: 3,
        peers_total: 3,
        vault_reveals_total: 4,
        vault_denials_total: 0,
        actors_active: 12,
        schedules_active: 2,
        leases_active: 5,
        mandatory_kek_rotation_required: false,
    });

    let mut buf = aspen_tui::canvas::ScreenBuffer::new(aspen_tui::canvas::ScreenSize { width: 100, height: 14 });
    top.render(&mut buf);
    let top_text = buf.render_plain_text();
    assert!(top_text.contains("ASPEN CLUSTER TOP"));
    assert!(top_text.contains(aspen_tui::READ_ONLY_DIAGNOSTIC_BANNER));
    assert!(top_text.contains("node-alpha"));
    assert!(top_text.contains("eBPF: connected"));

    let mut ansi_bytes = Vec::new();
    assert!(buf.flush_to_writer(&mut ansi_bytes).is_ok());
    assert!(!ansi_bytes.is_empty());

    let mut entries = std::collections::BTreeMap::new();
    entries.insert(String::from("counter"), b"42".to_vec());
    let mut inspect = aspen_tui::views::entity::ActorInspectView::new("actor:counter");
    inspect.set_snapshot(aspen_tui::views::entity::ActorSnapshot {
        actor_id: String::from("actor:counter"),
        incarnation_id: String::from("inc-01"),
        generation: 3,
        last_turn_index: 9,
        last_cause_kind: String::from("external-rpc"),
        causal_parent_ref: Some(digest(99)),
        state_root: digest(55),
        state_entries: entries,
    });
    inspect.render(&mut buf);
    let inspect_text = buf.render_plain_text();
    assert!(inspect_text.contains("ASPEN ACTOR INSPECT (actor:counter)"));
    assert!(inspect_text.contains("counter = \"42\""));
}

#[test]
fn dataspace_watch_view_respects_mid_stream_revocation() {
    let fence = molten_node_host::observability::ObserveGrantFence::new(1);
    let mut hub = molten_node_host::observability::ObserveStreamHub::new(fence.clone());
    let kind = molten_node_host::observability::ObserveStreamKind::DataspaceWatch {
        pattern: String::from("orders/*"),
    };
    let grant = molten_node_host::observability::ObserveGrant {
        grant_id: String::from("g-watch"),
        scope: String::from(molten_node_host::observability::SCOPE_DATASPACE_WATCH),
        generation: 1,
        expires_at_ms: 50_000,
    };
    let sub_id = hub.subscribe(kind.clone(), Some(&grant), molten_node_host::observability::ObserveSubscribeOptions {
        now_ms: 1_000,
        max_frames: 8,
    });
    assert!(sub_id.is_ok());
    let Ok(sub_id) = sub_id else {
        return;
    };
    let _ = hub.publish(&kind, "orders/42 asserted", 1_100);
    let _ = hub.publish(&kind, "orders/43 asserted", 1_200);

    let mut watch = aspen_tui::views::feed::DataspaceWatchView::new("orders/*");
    if let Ok(Some(frame)) = hub.release_next_frame(molten_node_host::observability::FrameReleaseInput {
        subscriber_id: sub_id,
        now_ms: 1_250,
    }) {
        watch.ingest_frame(frame);
    }
    let _ = fence.revoke_grant("g-watch");
    if let Err(err) = hub.release_next_frame(molten_node_host::observability::FrameReleaseInput {
        subscriber_id: sub_id,
        now_ms: 1_300,
    }) {
        watch.apply_stream_error(&err);
    }
    assert!(matches!(watch.status(), aspen_tui::views::feed::StreamStatus::Revoked(_)));

    let mut buf = aspen_tui::canvas::ScreenBuffer::new(aspen_tui::canvas::ScreenSize { width: 100, height: 14 });
    watch.render(&mut buf);
    let watch_text = buf.render_plain_text();
    assert!(watch_text.contains("orders/42 asserted"));
    assert!(!watch_text.contains("orders/43 asserted"));
    assert!(watch_text.contains("[REVOKED]"));
}

#[test]
fn trace_debug_view_refuses_diagnostic_redacted_and_evicted_capsules_fail_closed() {
    let redacted =
        seal_capsule(molten_core::fabric_observability::CapsuleKind::DiagnosticRedacted).expect("redacted capsule");
    let redacted_open = aspen_tui::views::timetravel::TraceDebugView::open(redacted);
    assert!(matches!(
        redacted_open,
        Err(ref issues) if issues.contains(&molten_core::fabric_observability::CapsuleIssue::ExactReplayDeniedRedactedCapsule)
    ));

    let mut evicted =
        seal_capsule(molten_core::fabric_observability::CapsuleKind::ReplayComplete).expect("evicted capsule");
    evicted.eviction_watermark.evicted_turn_count = 1;
    let evicted_open = aspen_tui::views::timetravel::TraceDebugView::open(evicted);
    assert!(matches!(
        evicted_open,
        Err(ref issues) if issues.iter().any(|issue| matches!(
            issue,
            molten_core::fabric_observability::CapsuleIssue::ExactReplayDeniedEvictedTurns { .. }
        ))
    ));
}

#[test]
fn trace_debug_view_steps_diffs_and_highlights_first_divergence() {
    let replay_capsule =
        seal_capsule(molten_core::fabric_observability::CapsuleKind::ReplayComplete).expect("replay capsule");
    let opened = aspen_tui::views::timetravel::TraceDebugView::open(replay_capsule.clone());
    assert!(opened.is_ok(), "ReplayComplete capsule must open cleanly");
    let Ok(mut debugger) = opened else {
        return;
    };
    assert!(debugger.session().is_network_disabled());
    assert_eq!(
        debugger.apply_command(aspen_tui::views::timetravel::DebugCommand::StepForward),
        aspen_tui::views::timetravel::DebugFeedback::Moved {
            cursor: 1,
            turn_count: 2,
        }
    );

    let mut buf = aspen_tui::canvas::ScreenBuffer::new(aspen_tui::canvas::ScreenSize { width: 110, height: 20 });
    debugger.render(&mut buf);
    let turn0_screen = buf.render_plain_text();
    assert!(turn0_screen.contains("NETWORK DISABLED"));
    assert!(turn0_screen.contains("+ status = \"warm\""));
    assert!(turn0_screen.contains("~ counter: \"0\" -> \"1\""));

    let _ = debugger.apply_command(aspen_tui::views::timetravel::DebugCommand::StepForward);
    let mut app = aspen_tui::shell::TerminalApp::new();
    app.attach_trace_debugger(debugger);
    assert_eq!(app.active_view(), aspen_tui::shell::ActiveView::TraceDebug);
    app.handle_key_event(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('p'),
        crossterm::event::KeyModifiers::NONE,
    ));

    if let Some(attached) = &mut app.trace_debug {
        assert_eq!(attached.session().cursor(), 1);
        let mut candidate_turns: Vec<molten_core::fabric_observability::ReplayTurnOutcome> = replay_capsule
            .turns
            .iter()
            .map(molten_core::fabric_observability::ReplayTurnOutcome::from_recorded_turn)
            .collect();
        if let Some(second) = candidate_turns.get_mut(1) {
            second.after_state_root = digest(0xee);
            second.state_entries_after.insert(String::from("counter"), b"99".to_vec());
        }
        let divergence = attached.evaluate_divergence(&candidate_turns);
        assert!(matches!(
            divergence,
            Some(div)
                if div.turn_index == 1
                    && div.kind == molten_core::fabric_observability::TimeTravelDivergenceKind::StateRootMismatch
                    && div.first_diverging_key.as_deref() == Some("counter")
        ));
    }

    app.render(&mut buf);
    let diverged_screen = buf.render_plain_text();
    assert!(diverged_screen.contains("FIRST DIVERGENCE: turn=1 kind=state-root-mismatch key=counter"));

    app.handle_key_event(crossterm::event::KeyEvent::new(
        crossterm::event::KeyCode::Char('q'),
        crossterm::event::KeyModifiers::NONE,
    ));
    assert!(app.is_quit_requested());
}
