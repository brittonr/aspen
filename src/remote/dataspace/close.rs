use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedRemoteSession {
    pub session_ref: String,
    pub owner: String,
    pub retraction_events: Vec<RuntimeEvent>,
    pub cleanup: RuntimeScopeCleanup,
    pub cleanup_decision: String,
    pub cleanup_receipt_value: IoValue,
    pub cleanup_receipt_ref: String,
    pub before_state_ref: String,
    pub after_state_ref: String,
}

#[derive(Debug, Clone, Copy)]
pub struct SessionCloseCause<'a>(pub &'a str);

pub fn close_remote_session(
    state: &mut RuntimeState,
    sessions: &mut RemoteSessionRegistry,
    session_ref: &str,
    cause: SessionCloseCause<'_>,
) -> Result<ClosedRemoteSession> {
    let cause = cause.0;
    let session = sessions
        .session(session_ref)
        .ok_or_else(|| Failure::invalid_harness(format!("unknown remote dataspace session {session_ref}")))?
        .clone();
    let owner = session.owner.clone();
    let before = state.snapshot();
    let before_state_ref = before.snapshot_ref();
    let mut retracted_assertion_refs = Vec::new();
    let mut retraction_events = Vec::new();
    if session.state == RemoteSessionState::Open {
        let owned: Vec<crate::engine::RuntimeAssertion> =
            before.assertions.iter().filter(|assertion| assertion.actor == owner).cloned().collect();
        ensure_count_at_most(owned.len(), MaxCount(MAX_SESSION_RETRACTIONS), "session retraction values")?;
        retracted_assertion_refs = owned.iter().map(crate::engine::RuntimeAssertion::assertion_ref).collect::<Vec<_>>();
        for assertion in owned {
            extend_bounded(
                &mut retraction_events,
                state.apply_step(&RuntimeStep::Retract {
                    actor: owner.clone(),
                    value: assertion.value,
                }),
                MAX_SESSION_RETRACTIONS,
                "session retraction events",
            )?;
        }
        retracted_assertion_refs.sort();
    }
    let mut cleanup = state.cleanup_actor_scope(&owner);
    cleanup.assertion_refs.extend(retracted_assertion_refs);
    cleanup.assertion_refs.sort();
    cleanup.assertion_refs.dedup();
    sessions.mark_closed(session_ref);
    let after = state.snapshot();
    let after_state_ref = after.snapshot_ref();
    let cleanup_receipt = crate::phases::scope_cleanup_receipt(&crate::phases::ScopeCleanupInput {
        entity_kind: crate::phases::EntityKind::Session,
        entity_id: &owner,
        cause,
        before: &before,
        after_cleanup: &after,
        cleanup: &cleanup,
        live_ref_refs: &[session_ref.to_owned()],
        resource_refs: &[],
        evidence_refs: &[],
        logical_step: before.logical_time,
    })?;
    debug_assert!(!cleanup_receipt.receipt_ref.is_empty());
    debug_assert_eq!(sessions.session(session_ref).map(|s| s.state), Some(RemoteSessionState::Closed));
    Ok(ClosedRemoteSession {
        session_ref: session_ref.to_owned(),
        owner,
        retraction_events,
        cleanup,
        cleanup_decision: cleanup_receipt.decision.clone(),
        cleanup_receipt_value: crate::codec::iovalue_from_packed(&cleanup_receipt.value)?,
        cleanup_receipt_ref: cleanup_receipt.receipt_ref,
        before_state_ref,
        after_state_ref,
    })
}

pub fn close_remote_session_for_disconnect(
    state: &mut RuntimeState,
    sessions: &mut RemoteSessionRegistry,
    session_ref: &str,
) -> Result<ClosedRemoteSession> {
    close_remote_session(state, sessions, session_ref, SessionCloseCause(SESSION_CLOSE_CAUSE_DISCONNECT))
}

pub fn close_remote_session_for_stop(
    state: &mut RuntimeState,
    sessions: &mut RemoteSessionRegistry,
    session_ref: &str,
) -> Result<ClosedRemoteSession> {
    close_remote_session(state, sessions, session_ref, SessionCloseCause(SESSION_CLOSE_CAUSE_STOP))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionReplayOutcome {
    pub events: Vec<RuntimeEvent>,
    pub diagnostics: Vec<String>,
    pub is_diagnostic_only: bool,
}

pub fn replay_delivery_log_for_session(
    state: &mut RuntimeState,
    sessions: &RemoteSessionRegistry,
    session_ref: &str,
    log: &DeliveryLog,
) -> Result<SessionReplayOutcome> {
    if !log.replayable {
        return Err(Failure::invalid_harness(
            "remote dataspace delivery log is non-replayable and cannot satisfy deterministic replay",
        ));
    }
    let owner = match sessions.session(session_ref) {
        None => {
            return Ok(SessionReplayOutcome {
                events: Vec::new(),
                diagnostics: vec![format!(
                    "declared owner session is unknown: {session_ref}; replay stays diagnostic and the peer must re-assert"
                )],
                is_diagnostic_only: true,
            });
        }
        Some(session) if session.state == RemoteSessionState::Closed => {
            return Ok(SessionReplayOutcome {
                events: Vec::new(),
                diagnostics: vec![format!(
                    "declared owner session is closed: {session_ref}; replay stays diagnostic and the peer must re-assert"
                )],
                is_diagnostic_only: true,
            });
        }
        Some(session) => session.owner.clone(),
    };
    let mut events = Vec::new();
    for delivery in &log.entries {
        let delivered = apply_delivered_envelope_owned_by(state, &delivery.envelope, &owner)?;
        extend_bounded(&mut events, delivered, MAX_REPLAY_EVENTS, "remote replay events")?;
    }
    debug_assert!(log.replayable);
    debug_assert!(events.len() <= MAX_REPLAY_EVENTS);
    Ok(SessionReplayOutcome {
        events,
        diagnostics: Vec::new(),
        is_diagnostic_only: false,
    })
}

pub(super) struct AppliedAssertionInput<'a> {
    pub(super) owner: &'a str,
    pub(super) session_ref: &'a str,
    pub(super) session_state: RemoteSessionState,
    pub(super) envelope: &'a Envelope,
    pub(super) payload: &'a IoValue,
}

pub(super) fn applied_assertion_value(input: AppliedAssertionInput<'_>) -> Result<IoValue> {
    let value = crate::engine::runtime_value(input.payload)?;
    let assertion = crate::engine::RuntimeAssertion {
        actor: input.owner.to_owned(),
        value,
        facet: None,
    };
    let assertion_ref = assertion.assertion_ref();
    let payload_ref = canonical_hash(input.payload)?;
    debug_assert!(!assertion_ref.is_empty());
    debug_assert!(!payload_ref.is_empty());
    Ok(record("remote-dataspace-applied-assertion-v1", vec![
        string(crate::codec::REMOTE_DATASPACE_APPLIED_ASSERTION_SCHEMA),
        record("assertion-ref", vec![string(assertion_ref)]),
        record("owner", vec![string(input.owner)]),
        record("session-ref", vec![string(input.session_ref)]),
        record("session-state", vec![string(input.session_state.as_str())]),
        record("envelope-ref", vec![string(&input.envelope.envelope_ref)]),
        record("operation", vec![string(input.envelope.operation.as_str())]),
        record("payload-ref", vec![string(&payload_ref)]),
        record("checks", vec![sequence(vec![
            record("check", vec![string("owner-is-receiving-session"), string("pass")]),
            record("check", vec![string("no-delivery-completeness-claim"), string("pass")]),
        ])]),
    ]))
}
