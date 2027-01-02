//! The committed registry state: entries keyed by namespace and name, and the client sessions
//! whose sequences make proposals idempotent, both in canonical order.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ClientSequenceKey {
    client_session: String,
    sequence: u64,
}

impl ClientSequenceKey {
    pub(crate) fn of(record: &super::ClientSessionRecord) -> Self {
        Self {
            client_session: record.client_session.clone(),
            sequence: record.sequence,
        }
    }
}

/// The state's entries and sessions as ordered maps, for applying one command.
pub(crate) struct RegistryMaps {
    pub(crate) entries: alloc::collections::BTreeMap<super::ControlRegistryKey, String>,
    pub(crate) sessions: alloc::collections::BTreeMap<ClientSequenceKey, super::ClientSessionRecord>,
}

pub fn initial_control_registry_state() -> super::denial::Result<super::types::ControlRegistryState> {
    parse_control_registry_state(&control_registry_state_value(Vec::new(), Vec::new())?)
}

pub fn control_registry_state_value(
    mut entries: Vec<super::ControlRegistryEntry>,
    mut client_sessions: Vec<super::ClientSessionRecord>,
) -> super::denial::Result<molten_preserves_core::model::PackedValue> {
    super::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: entries.len(),
            maximum: super::MAX_RAFT_ENTRIES,
        },
        "control registry entries",
    )?;
    super::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: client_sessions.len(),
            maximum: super::MAX_RAFT_ENTRIES,
        },
        "control registry client sessions",
    )?;
    entries.sort_by(|left, right| {
        left.namespace
            .cmp(&right.namespace)
            .then_with(|| left.name.cmp(&right.name))
            .then_with(|| left.target_ref.cmp(&right.target_ref))
    });
    client_sessions.sort_by(|left, right| {
        left.client_session
            .cmp(&right.client_session)
            .then_with(|| left.sequence.cmp(&right.sequence))
            .then_with(|| left.result_command_ref.cmp(&right.result_command_ref))
    });
    let entry_values = entries.iter().map(entry_value).collect();
    let session_values = client_sessions.iter().map(session_record_value).collect();
    debug_assert!(entries.len() <= super::MAX_RAFT_ENTRIES);
    debug_assert!(client_sessions.len() <= super::MAX_RAFT_ENTRIES);
    Ok(molten_preserves_core::build::record("control-registry-state-v1", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::CONTROL_REGISTRY_STATE_SCHEMA),
        molten_preserves_core::build::record("entries", vec![molten_preserves_core::build::sequence(entry_values)]),
        molten_preserves_core::build::record("client-sessions", vec![molten_preserves_core::build::sequence(
            session_values,
        )]),
        molten_preserves_core::build::checks_value(&[
            ("deterministic-map-order", "pass"),
            ("control-plane-namespaces", "pass"),
        ]),
    ]))
}

fn entry_value(entry: &super::ControlRegistryEntry) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("entry", vec![
        molten_preserves_core::build::string(&entry.namespace),
        molten_preserves_core::build::string(&entry.name),
        molten_preserves_core::build::string(&entry.target_ref),
    ])
}

/// `<session client sequence result-command-ref>`, as the state and the session store hold it.
pub fn session_record_value(session: &super::ClientSessionRecord) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("session", vec![
        molten_preserves_core::build::string(&session.client_session),
        molten_preserves_core::build::u64_value(session.sequence),
        molten_preserves_core::build::string(&session.result_command_ref),
    ])
}

pub fn parse_control_registry_state(
    value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<super::types::ControlRegistryState> {
    let fields = super::columns::record_fields_or(
        value,
        crate::roster::screening::RegistryLabel("control-registry-state-v1"),
        4,
        "expected <control-registry-state-v1 ...>",
    )?;
    super::columns::require_schema(
        &fields[0],
        molten_preserves_core::schema::CONTROL_REGISTRY_STATE_SCHEMA,
        crate::roster::screening::RegistryLabel("control registry state schema"),
    )?;
    let entries = parse_registry_entries(&fields[1])?;
    let client_sessions = parse_client_sessions(&fields[2])?;
    super::columns::require_check(
        &super::columns::parse_checks(&fields[3])?,
        "deterministic-map-order",
        crate::roster::screening::RegistryLabel("control registry state"),
    )?;
    debug_assert_eq!(fields.len(), 4);
    debug_assert!(entries.len() <= super::MAX_RAFT_ENTRIES);
    Ok(super::types::ControlRegistryState {
        state_ref: molten_preserves_core::build::canonical_hash(value),
        entries,
        client_sessions,
        value: value.clone(),
    })
}

fn parse_registry_entries(
    value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<Vec<super::ControlRegistryEntry>> {
    let values = super::columns::field_sequence(value, "entries")?;
    super::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: values.len(),
            maximum: super::MAX_RAFT_ENTRIES,
        },
        "control registry entries",
    )?;
    values.iter().map(parse_registry_entry).collect()
}

fn parse_registry_entry(
    entry: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<super::ControlRegistryEntry> {
    let [namespace, name, target_ref] = super::columns::record_fields_or(
        entry,
        crate::roster::screening::RegistryLabel("entry"),
        3,
        "expected control registry entry",
    )?
    else {
        return Err(super::denial::RegistryError::Denied("expected control registry entry"));
    };
    let namespace = super::columns::required_string(namespace, "entry namespace")?;
    super::screening::validate_namespace(&namespace)?;
    let name = super::columns::required_string(name, "entry name")?;
    super::screening::validate_non_empty(&name, crate::roster::screening::RegistryLabel("entry name"))?;
    debug_assert!(!namespace.is_empty());
    debug_assert!(!name.is_empty());
    Ok(super::ControlRegistryEntry {
        namespace,
        name,
        target_ref: super::columns::required_ref(target_ref, "entry target ref")?,
    })
}

fn parse_client_sessions(
    value: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<Vec<super::ClientSessionRecord>> {
    let values = super::columns::field_sequence(value, "client-sessions")?;
    super::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: values.len(),
            maximum: super::MAX_RAFT_ENTRIES,
        },
        "control registry client sessions",
    )?;
    values.iter().map(parse_client_session).collect()
}

fn parse_client_session(
    session: &molten_preserves_core::model::PackedValue,
) -> super::denial::Result<super::ClientSessionRecord> {
    let [client_session, sequence, command_ref] = super::columns::record_fields_or(
        session,
        crate::roster::screening::RegistryLabel("session"),
        3,
        "expected client session record",
    )?
    else {
        return Err(super::denial::RegistryError::Denied("expected client session record"));
    };
    let client_session = super::columns::required_string(client_session, "client session id")?;
    super::screening::validate_client_session(&client_session)?;
    Ok(super::ClientSessionRecord {
        client_session,
        sequence: super::columns::required_u64(sequence, "client session sequence")?,
        result_command_ref: super::columns::required_ref(command_ref, "client session command ref")?,
    })
}

pub(crate) fn state_maps(state: &super::types::ControlRegistryState) -> super::denial::Result<RegistryMaps> {
    let entries = state
        .entries
        .iter()
        .map(|entry| (super::ControlRegistryKey::of(entry), entry.target_ref.clone()))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    if entries.len() != state.entries.len() {
        return Err(super::denial::RegistryError::Denied("duplicate control registry entry key"));
    }
    let sessions = state
        .client_sessions
        .iter()
        .map(|session| (ClientSequenceKey::of(session), session.clone()))
        .collect::<alloc::collections::BTreeMap<_, _>>();
    if sessions.len() != state.client_sessions.len() {
        return Err(super::denial::RegistryError::Denied("duplicate control registry client sequence"));
    }
    Ok(RegistryMaps { entries, sessions })
}

pub(crate) fn entries_from_map(
    entries: &alloc::collections::BTreeMap<super::ControlRegistryKey, String>,
) -> Vec<super::ControlRegistryEntry> {
    entries
        .iter()
        .map(|(key, target_ref)| super::ControlRegistryEntry {
            namespace: key.namespace.clone(),
            name: key.name.clone(),
            target_ref: target_ref.clone(),
        })
        .collect()
}

pub(crate) fn sessions_from_map(
    sessions: &alloc::collections::BTreeMap<ClientSequenceKey, super::ClientSessionRecord>,
) -> Vec<super::ClientSessionRecord> {
    sessions.values().cloned().collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegistryEntryKey<'a> {
    pub namespace: &'a str,
    pub name: &'a str,
}

/// The committed entry for `key`, if any.
pub fn find_entry<'a>(
    state: &'a super::types::ControlRegistryState,
    key: RegistryEntryKey<'_>,
) -> Option<&'a super::ControlRegistryEntry> {
    state.entries.iter().find(|entry| entry.namespace == key.namespace && entry.name == key.name)
}
