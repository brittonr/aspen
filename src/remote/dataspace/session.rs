use super::*;

pub(super) const MAX_REMOTE_SESSIONS: usize = 1_024;
pub(super) const MAX_SESSION_RETRACTIONS: usize = 4_096;
const _: () = assert!(MAX_REMOTE_SESSIONS > 0);
const _: () = assert!(MAX_SESSION_RETRACTIONS > 0);

pub(super) const SESSION_STATE_OPEN: &str = "open";
pub(super) const SESSION_STATE_CLOSED: &str = "closed";
pub(super) const SESSION_CLOSE_CAUSE_DISCONNECT: &str = "disconnect";
pub(super) const SESSION_CLOSE_CAUSE_STOP: &str = "stop";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RemoteSessionState {
    Open,
    Closed,
}

impl RemoteSessionState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => SESSION_STATE_OPEN,
            Self::Closed => SESSION_STATE_CLOSED,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteSession {
    pub session_ref: String,
    pub owner: String,
    pub receiver_peer: String,
    pub topic: String,
    pub generation: u64,
    pub state: RemoteSessionState,
    /// The references the peer was introduced to when the session opened.
    pub bootstrap_references: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteSessionRegistry {
    sessions: std::collections::BTreeMap<String, RemoteSession>,
}

/// Peer, topic, and generation identifying one dataspace session.
#[derive(Debug, Clone, Copy)]
pub struct SessionScope<'a> {
    pub receiver_peer: &'a str,
    pub topic: &'a str,
    pub generation: u64,
}

impl RemoteSessionRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open_session(&mut self, scope: SessionScope<'_>) -> Result<RemoteSession> {
        self.open_session_with_bootstrap(scope, &[])
    }

    /// Open a session that starts with the given bootstrap references.
    pub fn open_session_with_bootstrap(
        &mut self,
        scope: SessionScope<'_>,
        bootstrap_references: &[String],
    ) -> Result<RemoteSession> {
        validate_name(scope.receiver_peer, FieldTag("receiver peer"))?;
        validate_name(scope.topic, FieldTag("topic"))?;
        let session_ref = remote_session_ref(scope)?;
        if let Some(existing) = self.sessions.get(&session_ref) {
            return Err(Failure::invalid_harness(format!(
                "remote dataspace session identity {session_ref} is already recorded as {} and cannot be reused",
                existing.state.as_str()
            )));
        }
        ensure_count_at_most(self.sessions.len(), MaxCount(MAX_REMOTE_SESSIONS), "remote dataspace sessions")?;
        let session = RemoteSession {
            owner: remote_session_owner(scope),
            session_ref,
            receiver_peer: scope.receiver_peer.to_owned(),
            topic: scope.topic.to_owned(),
            generation: scope.generation,
            state: RemoteSessionState::Open,
            bootstrap_references: bootstrap_references.to_vec(),
        };
        self.sessions.insert(session.session_ref.clone(), session.clone());
        Ok(session)
    }

    pub fn session(&self, session_ref: &str) -> Option<&RemoteSession> {
        self.sessions.get(session_ref)
    }

    pub(super) fn mark_closed(&mut self, session_ref: &str) {
        if let Some(session) = self.sessions.get_mut(session_ref)
            && session.state == RemoteSessionState::Open
        {
            session.state = RemoteSessionState::Closed;
        }
    }
}

pub fn remote_session_ref(scope: SessionScope<'_>) -> Result<String> {
    canonical_hash(&record("remote-dataspace-session-v1", vec![
        string(crate::codec::REMOTE_DATASPACE_SESSION_SCHEMA),
        record("receiver-peer", vec![string(scope.receiver_peer)]),
        record("topic", vec![string(scope.topic)]),
        record("generation", vec![u64_value(scope.generation)]),
    ]))
}

pub fn remote_session_owner(scope: SessionScope<'_>) -> String {
    format!("session:{}/{}:{}", scope.receiver_peer, scope.topic, scope.generation)
}

pub(super) fn u64_value(value: u64) -> IoValue {
    crate::codec::u64_value(value)
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SessionAdmission {
    Applied(SessionApplied),
    Denied(SessionDenial),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionApplied {
    pub session_ref: String,
    pub owner: String,
    pub events: Vec<RuntimeEvent>,
    pub admission_receipt_value: IoValue,
    pub applied_assertion_value: Option<IoValue>,
    pub turn_journal_context_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionDenial {
    pub session_ref: String,
    pub admission_receipt_value: IoValue,
    pub diagnostics: Vec<String>,
}

pub fn apply_delivered_envelope_owned_by(
    state: &mut RuntimeState,
    envelope: &Envelope,
    owner: &str,
) -> Result<Vec<RuntimeEvent>> {
    validate_envelope_identity(envelope)?;
    let payload = crate::engine::runtime_value(&envelope.payload)?;
    let step = remote_operation_step(envelope, owner, payload)?;
    Ok(state.apply_step(&step))
}

pub(super) fn remote_operation_step(envelope: &Envelope, owner: &str, payload: RuntimeValue) -> Result<RuntimeStep> {
    Ok(match envelope.operation {
        Operation::Assert => RuntimeStep::Assert {
            actor: owner.to_owned(),
            value: payload,
        },
        Operation::Retract => RuntimeStep::Retract {
            actor: owner.to_owned(),
            value: payload,
        },
        Operation::Observe => RuntimeStep::Observe {
            actor: owner.to_owned(),
            pattern: payload,
        },
        Operation::Message => RuntimeStep::Send {
            from: owner.to_owned(),
            to: format!("{}:inbox", envelope.to_peer),
            body: payload,
        },
    })
}

pub fn admit_and_apply_delivered_envelope_for_session(
    state: &mut RuntimeState,
    sessions: &RemoteSessionRegistry,
    session_ref: &str,
    delivery: &Delivery,
    evidence: &DeliveryEvidence,
) -> Result<SessionAdmission> {
    let transport_receipt_ref = canonical_hash(&delivery.receipt_value)?;
    if let Some(diagnostics) = declared_owner_diagnostics(sessions, session_ref) {
        let receipt = TransportReceiptRef(&transport_receipt_ref);
        return Ok(deny_session_admission(session_ref, &delivery.envelope, receipt, diagnostics));
    }
    let session = sessions
        .session(session_ref)
        .ok_or_else(|| Failure::invalid_harness(format!("declared owner session is unknown: {session_ref}")))?;
    let owner = session.owner.clone();
    let introduced = IntroducedReferences::derive(state, &owner, &session.bootstrap_references);
    let unintroduced = if delivery.envelope.operation == Operation::Message {
        introduced.unknown(&message_references(&delivery.envelope.payload, &delivery.envelope.content_refs)?)
    } else {
        Vec::new()
    };
    if !unintroduced.is_empty() {
        let diagnostics: Vec<String> = unintroduced
            .iter()
            .map(|reference| format!("message carries unintroduced reference {reference}"))
            .collect();
        let receipt = TransportReceiptRef(&transport_receipt_ref);
        return Ok(deny_session_admission(session_ref, &delivery.envelope, receipt, diagnostics));
    }
    validate_delivery_evidence(&delivery.envelope, evidence)?;
    let turn_journal_context_ref_value = turn_journal_context_ref(delivery)?;
    let turn_context_refs = vec![turn_journal_context_ref_value.clone(), transport_receipt_ref.clone()];
    let admission_receipt_value = remote_admission_receipt_value(AdmissionReceiptInput {
        decision: "pass",
        envelope: &delivery.envelope,
        transport_receipt_ref: &transport_receipt_ref,
        evidence,
        turn_context_refs: &turn_context_refs,
        diagnostics: Vec::new(),
    });
    let events = apply_delivered_envelope_owned_by(state, &delivery.envelope, &owner)?;
    let applied_assertion_value = (delivery.envelope.operation == Operation::Assert)
        .then(|| {
            applied_assertion_value(AppliedAssertionInput {
                owner: &owner,
                session_ref,
                session_state: RemoteSessionState::Open,
                envelope: &delivery.envelope,
                payload: &delivery.envelope.payload,
            })
        })
        .transpose()?;
    Ok(SessionAdmission::Applied(SessionApplied {
        session_ref: session_ref.to_owned(),
        owner,
        events,
        admission_receipt_value,
        applied_assertion_value,
        turn_journal_context_ref: turn_journal_context_ref_value,
    }))
}

struct TransportReceiptRef<'a>(&'a str);

fn deny_session_admission(
    session_ref: &str,
    envelope: &Envelope,
    transport_receipt_ref: TransportReceiptRef<'_>,
    diagnostics: Vec<String>,
) -> SessionAdmission {
    SessionAdmission::Denied(SessionDenial {
        session_ref: session_ref.to_owned(),
        admission_receipt_value: deny_admission_receipt_value(envelope, transport_receipt_ref.0, diagnostics.clone()),
        diagnostics,
    })
}

fn declared_owner_diagnostics(sessions: &RemoteSessionRegistry, session_ref: &str) -> Option<Vec<String>> {
    match sessions.session(session_ref) {
        None => Some(vec![format!("declared owner session is unknown: {session_ref}")]),
        Some(session) if session.state == RemoteSessionState::Closed => {
            Some(vec![format!("declared owner session is closed: {session_ref}")])
        }
        Some(_) => None,
    }
}

struct AppliedAssertionInput<'a> {
    owner: &'a str,
    session_ref: &'a str,
    session_state: RemoteSessionState,
    envelope: &'a Envelope,
    payload: &'a IoValue,
}

fn applied_assertion_value(input: AppliedAssertionInput<'_>) -> Result<IoValue> {
    let value = crate::engine::runtime_value(input.payload)?;
    let assertion = crate::engine::RuntimeAssertion {
        actor: input.owner.to_owned(),
        value,
        facet: None,
    };
    Ok(record("remote-dataspace-applied-assertion-v1", vec![
        string(crate::codec::REMOTE_DATASPACE_APPLIED_ASSERTION_SCHEMA),
        record("assertion-ref", vec![string(assertion.assertion_ref())]),
        record("owner", vec![string(input.owner)]),
        record("session-ref", vec![string(input.session_ref)]),
        record("session-state", vec![string(input.session_state.as_str())]),
        record("envelope-ref", vec![string(&input.envelope.envelope_ref)]),
        record("operation", vec![string(input.envelope.operation.as_str())]),
        record("payload-ref", vec![string(&canonical_hash(input.payload)?)]),
        record("checks", vec![sequence(vec![
            record("check", vec![string("owner-is-receiving-session"), string("pass")]),
            record("check", vec![string("no-delivery-completeness-claim"), string("pass")]),
        ])]),
    ]))
}
