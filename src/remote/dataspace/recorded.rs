use super::*;

#[path = "logged/journal.rs"]
mod journal;

pub(super) use self::journal::*;

// Capability-authenticated local/recorded remote session owner.
// r[impl molten.remote_dataspace.recorded_session_source]
pub(super) const RECORDED_SESSIONS: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("remote_recorded_sessions_v1");
pub(super) const MAX_RECORDED_SESSION_BYTES: usize = 4_194_304;
pub(super) const MAX_RECORDED_OBSERVATIONS: usize = 4_096;
// A fixed close observation (two 71-byte refs, fixed payload and bounded sequence)
// fits within this reserve, so a full live history can still retire its generation.
pub(super) const RECORDED_CLOSE_RESERVE_BYTES: usize = 1_024;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RecordedSessionData {
    pub(super) sender: String,
    pub(super) receiver: String,
    pub(super) topic: String,
    pub(super) generation: u64,
    pub(super) session_ref: String,
    pub(super) sender_identity: String,
    pub(super) receiver_identity: String,
    pub(super) closed: bool,
    pub(super) observations: Vec<RecordedObservation>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RecordedObservation {
    pub(super) sequence: u64,
    pub(super) predecessor: String,
    pub(super) operation: String,
    pub(super) payload: Vec<u8>,
    pub(super) content_refs: Vec<String>,
    pub(super) source_envelope_ref: Option<String>,
    pub(super) observation_ref: String,
}

pub(super) struct RecordedTransitionInput<'a> {
    pub(super) sender: &'a str,
    pub(super) topic: &'a str,
    pub(super) generation: u64,
    pub(super) operation: &'a str,
    pub(super) payload: &'a IoValue,
    pub(super) content_refs: &'a [String],
    pub(super) source_envelope_ref: Option<&'a str>,
}

/// The receiver's admitted local recording capability. Not a network admission.
/// There is deliberately no API to import a caller-carried snapshot or ref list.
pub struct RecordedSessionStore {
    pub(super) database: redb::Database,
    pub(super) receiver: String,
    pub(super) receiver_identity: String,
    pub(super) receiver_root: crate::node_state::DirectoryRoot,
}

/// A generation-bound borrow of the live receiver owner, not a cached snapshot.
pub struct SenderSessionView<'a> {
    pub(super) store: &'a RecordedSessionStore,
    pub(super) key: String,
    pub(super) generation: u64,
    pub(super) sender_root: crate::node_state::DirectoryRoot,
}

pub struct RecordedSessionCommit {
    pub session_ref: String,
    pub generation: u64,
    pub observation_ref: String,
    pub receipt_value: IoValue,
}

#[octet::sealed_enum]
pub enum RecordedSessionOutcome {
    Committed(RecordedSessionCommit),
    Denied {
        receipt_value: IoValue,
        diagnostics: Vec<String>,
    },
}

pub(super) fn require_recorded_commit(outcome: RecordedSessionOutcome) -> Result<RecordedSessionCommit> {
    match outcome {
        RecordedSessionOutcome::Committed(commit) => Ok(commit),
        RecordedSessionOutcome::Denied { receipt_value, .. } => {
            Err(recorded_error(crate::codec::to_text(&receipt_value)?))
        }
    }
}

/// The session coordinates a recorded denial receipt binds to.
pub(super) struct RecordedDenialInput<'a> {
    pub(super) sender: &'a str,
    pub(super) receiver: &'a str,
    pub(super) topic: &'a str,
    pub(super) generation: u64,
    pub(super) payload: &'a IoValue,
    pub(super) source_envelope_ref: Option<&'a str>,
}

pub(super) fn recorded_denial(input: &RecordedDenialInput<'_>, diagnostic: String) -> Result<RecordedSessionOutcome> {
    let receipt_value = record("remote-recorded-session-denial-v1", vec![
        string("deny"),
        string(input.sender),
        string(input.receiver),
        string(input.topic),
        u64_value(input.generation),
        string(canonical_hash(input.payload)?),
        sequence(vec![string(&diagnostic)]),
        sequence(input.source_envelope_ref.into_iter().map(string).collect()),
    ]);
    Ok(RecordedSessionOutcome::Denied {
        receipt_value,
        diagnostics: vec![diagnostic],
    })
}

pub(super) fn recorded_error(error: impl std::fmt::Display) -> Failure {
    Failure::invalid_harness(format!("recorded remote session: {error}"))
}

pub(super) fn recorded_identity(root: &crate::node_state::DirectoryRoot) -> Result<crate::credential::Identity> {
    let text = root.read_to_string(
        &crate::node_state::RelativePath::parse("identity.preserves")?,
        crate::node_state::MAX_NODE_STATE_FILE_BYTES,
    )?;
    crate::credential::parse_identity(&crate::codec::parse_text(&text)?)
}

/// Session addressing key for recorded session store commits and closes.
#[derive(Debug, Clone, Copy)]
pub struct SessionKey<'a> {
    pub sender: &'a str,
    pub topic: &'a str,
    pub generation: u64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct KeyParts<'a> {
    pub(super) sender: &'a str,
    pub(super) receiver: &'a str,
    pub(super) topic: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct PriorIdentities<'a> {
    pub(super) key: &'a str,
    pub(super) sender_identity: &'a str,
    pub(super) receiver_identity: &'a str,
}

pub(super) fn recorded_key(parts: KeyParts<'_>) -> Result<String> {
    canonical_hash(&record("remote-recorded-session-key-v1", vec![
        string(parts.sender),
        string(parts.receiver),
        string(parts.topic),
    ]))
}

pub(super) fn observation_value(data: &RecordedSessionData, observation: &RecordedObservation) -> Result<IoValue> {
    if let Some(reference) = &observation.source_envelope_ref {
        validate_content_ref(reference)?;
    }
    Ok(record("remote-recorded-session-observation-v1", vec![
        string(&data.session_ref),
        u64_value(data.generation),
        u64_value(observation.sequence),
        string(&observation.predecessor),
        string(&observation.operation),
        parse_canonical_bytes(&observation.payload)?,
        sequence(observation.content_refs.iter().map(string).collect()),
        sequence(observation.source_envelope_ref.iter().map(string).collect()),
    ]))
}

impl SenderSessionView<'_> {
    fn read_current(&self) -> Result<RecordedSessionData> {
        use redb::ReadableDatabase;
        let read = self.store.database.begin_read().map_err(recorded_error)?;
        let table = read.open_table(RECORDED_SESSIONS).map_err(recorded_error)?;
        let entry = table
            .get(self.key.as_str())
            .map_err(recorded_error)?
            .ok_or_else(|| recorded_error("unknown session"))?;
        let data = decode_recorded(entry.value())?;
        let receiver = recorded_identity(&self.store.receiver_root)?;
        let sender = recorded_identity(&self.sender_root)?;
        if receiver.identity_ref != data.receiver_identity || sender.identity_ref != data.sender_identity {
            return Err(recorded_error("initialized node identity changed; readmission required"));
        }
        if data_key(&data)? != self.key {
            return Err(recorded_error("recorded key binding mismatch"));
        }
        if data.generation != self.generation || data.closed || data.receiver_identity != self.store.receiver_identity {
            return Err(recorded_error("stale, closed, or identity-replaced session"));
        }
        debug_assert_eq!(data.generation, self.generation);
        debug_assert!(!data.closed);
        Ok(data)
    }

    pub(super) fn introduced_for(&self, parts: KeyParts<'_>) -> Result<IntroducedReferences> {
        let data = self.read_current()?;
        if parts.sender != data.sender || parts.receiver != data.receiver || parts.topic != data.topic {
            return Err(recorded_error("envelope peer/topic binding mismatch"));
        }
        replay_recorded(&data)
    }

    /// Read-only actual receiver runtime state for this current generation.
    /// Possessing a snapshot cannot construct a sender view or establish refs.
    pub fn snapshot(&self) -> Result<crate::engine::RuntimeSnapshot> {
        let data = self.read_current()?;
        Ok(journal::replay_recorded_state(&data)?.snapshot())
    }
}

pub(super) fn data_key(data: &RecordedSessionData) -> Result<String> {
    recorded_key(KeyParts {
        sender: &data.sender,
        receiver: &data.receiver,
        topic: &data.topic,
    })
}

pub(super) fn validate_prior_session(
    previous: Option<&RecordedSessionData>,
    expected: PriorIdentities<'_>,
) -> Result<u64> {
    let Some(prior) = previous else {
        return Ok(1);
    };
    if data_key(prior)? != expected.key {
        return Err(recorded_error("recorded key binding mismatch"));
    }
    replay_recorded(prior)?;
    if !prior.closed
        && prior.sender_identity == expected.sender_identity
        && prior.receiver_identity == expected.receiver_identity
    {
        return Err(recorded_error("close the current generation before readmission"));
    }
    prior.generation.checked_add(1).ok_or_else(|| recorded_error("generation exhausted"))
}

pub(super) struct OpenSessionTarget<'a> {
    pub(super) receiver: &'a str,
    pub(super) receiver_identity: &'a str,
    pub(super) topic: &'a str,
}

pub(super) fn build_open_session_data(
    sender: crate::credential::Identity,
    target: OpenSessionTarget<'_>,
    generation: u64,
) -> Result<RecordedSessionData> {
    let session_ref = canonical_hash(&record("remote-recorded-session-binding-v1", vec![
        string(&sender.node_id),
        string(target.receiver),
        string(target.topic),
        u64_value(generation),
        string(&sender.identity_ref),
        string(target.receiver_identity),
    ]))?;
    debug_assert!(!session_ref.is_empty());
    debug_assert!(generation >= 1);
    Ok(RecordedSessionData {
        sender: sender.node_id,
        receiver: target.receiver.to_owned(),
        topic: target.topic.to_owned(),
        generation,
        session_ref,
        sender_identity: sender.identity_ref,
        receiver_identity: target.receiver_identity.to_owned(),
        closed: false,
        observations: Vec::new(),
    })
}
