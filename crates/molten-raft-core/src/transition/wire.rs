//! Shape validation of a peer envelope, independent of any receiving replica's state.
//!
//! The `molten` shell runs it on every envelope it encodes for or decodes from the wire, and the
//! recovery transition runs it on typed simulation ingress, so both paths admit the same messages.

use crate::model::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[impl molten.fabric_consistency.live_raft]
pub fn validate_envelope(
    envelope: &ReplicaMessageEnvelope,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<()> {
    crate::denial::refs::validate_content_ref(&envelope.group_binding_ref)?;
    crate::denial::refs::validate_identifier(&envelope.from, crate::denial::refs::FieldLabel("Raft wire sender"))?;
    crate::denial::refs::validate_identifier(&envelope.to, crate::denial::refs::FieldLabel("Raft wire recipient"))?;
    if envelope.from == envelope.to {
        return Err(crate::denial::ReplicaError::Denied("Raft wire sender and recipient must differ"));
    }
    let is_recovery_message =
        matches!(envelope.message, Message::RecoveryQuery { .. } | Message::RecoveryReport { .. });
    let has_zero_term = envelope.message.term() == 0 && !is_recovery_message;
    let has_zero_epoch = envelope.message.config_epoch() == 0 || envelope.message.fencing_epoch() == 0;
    if envelope.service_generation == 0 || has_zero_term || has_zero_epoch {
        return Err(crate::denial::ReplicaError::Denied("Raft wire generation, term, and epochs must be positive"));
    }
    validate_embedded_sender(envelope)?;
    validate_recovery(envelope, identity)?;
    super::diskloss::notice::validate_shape(&envelope.message)?;
    validate_entries(&envelope.message, identity)
}

fn validate_embedded_sender(envelope: &ReplicaMessageEnvelope) -> crate::denial::Result<()> {
    let embedded = match &envelope.message {
        Message::RequestVote { candidate_id, .. } | Message::PreVote { candidate_id, .. } => candidate_id,
        Message::VoteResponse { voter_id, .. } | Message::PreVoteResponse { voter_id, .. } => voter_id,
        Message::AppendEntries { leader_id, .. }
        | Message::ReadProbe { leader_id, .. }
        | Message::InstallSnapshot { leader_id, .. }
        | Message::RebuildRequired { leader_id, .. }
        | Message::TimeoutNow { leader_id, .. } => leader_id,
        Message::AppendResponse { follower_id, .. }
        | Message::ReadAcknowledgement { follower_id, .. }
        | Message::SnapshotResponse { follower_id, .. } => follower_id,
        Message::RecoveryQuery { requester_id, .. } => requester_id,
        Message::RecoveryReport { peer_id, .. } => peer_id,
    };
    (embedded == &envelope.from)
        .then_some(())
        .ok_or(crate::denial::ReplicaError::Denied("Raft wire sender does not match the embedded sender"))
}

fn validate_entries(message: &Message, identity: &dyn crate::identity::ReplicaIdentity) -> crate::denial::Result<()> {
    match message {
        Message::ReadProbe { request_ref, .. } | Message::ReadAcknowledgement { request_ref, .. } => {
            crate::denial::refs::validate_content_ref(request_ref)
        }
        Message::PreVote { round_ref, .. } | Message::PreVoteResponse { round_ref, .. } => {
            crate::denial::refs::validate_content_ref(round_ref)
        }
        Message::InstallSnapshot { snapshot, .. } => validate_snapshot(snapshot, identity),
        Message::AppendEntries {
            term,
            prev_log_index,
            entries,
            ..
        } => validate_append(
            AppendHeader {
                term: *term,
                prev_log_index: *prev_log_index,
            },
            entries,
        ),
        Message::RecoveryQuery { .. }
        | Message::RecoveryReport { .. }
        | Message::RequestVote { .. }
        | Message::VoteResponse { .. }
        | Message::AppendResponse { .. }
        | Message::SnapshotResponse { .. }
        | Message::RebuildRequired { .. }
        | Message::TimeoutNow { .. } => Ok(()),
    }
}

#[derive(Clone, Copy)]
struct AppendHeader {
    term: u64,
    prev_log_index: u64,
}

fn validate_append(header: AppendHeader, entries: &[ReplicatedEntry]) -> crate::denial::Result<()> {
    if entries.len() > MAX_REPLICA_MESSAGE_ENTRIES {
        return Err(crate::denial::ReplicaError::Denied("Raft wire entries exceed the message bound"));
    }
    let mut expected = header
        .prev_log_index
        .checked_add(NEXT_LOG_INDEX_STEP)
        .ok_or(crate::denial::ReplicaError::Overflow("Raft wire entry index overflow"))?;
    for entry in entries {
        if entry.index != expected || entry.term == 0 || entry.term > header.term {
            return Err(crate::denial::ReplicaError::Denied(
                "Raft wire entries are non-contiguous or use an invalid term",
            ));
        }
        validate_entry_refs(entry)?;
        expected = expected
            .checked_add(NEXT_LOG_INDEX_STEP)
            .ok_or(crate::denial::ReplicaError::Overflow("Raft wire entry index overflow"))?;
    }
    debug_assert!(entries.len() <= MAX_REPLICA_MESSAGE_ENTRIES);
    debug_assert!(expected > header.prev_log_index);
    Ok(())
}

fn validate_entry_refs(entry: &ReplicatedEntry) -> crate::denial::Result<()> {
    for reference in [&entry.request_ref, &entry.command_ref, &entry.command_schema_ref] {
        crate::denial::refs::validate_content_ref(reference)?;
    }
    Ok(())
}

fn validate_snapshot(
    snapshot: &ReplicaSnapshot,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<()> {
    for reference in [
        &snapshot.snapshot_ref,
        &snapshot.group_binding_ref,
        &snapshot.membership_ref,
        &snapshot.application_state_ref,
    ] {
        crate::denial::refs::validate_content_ref(reference)?;
    }
    let has_invalid_boundary = snapshot.last_included_index == INITIAL_COMMIT_INDEX
        || snapshot.last_included_term == INITIAL_TERM
        || snapshot.completed_requests.len() > MAX_REPLICA_LOG_ENTRIES;
    if snapshot.snapshot_ref != identity.snapshot_ref(snapshot)? || has_invalid_boundary {
        return Err(crate::denial::ReplicaError::Denied("Raft wire snapshot identity or boundary is invalid"));
    }
    for (request_ref, index) in &snapshot.completed_requests {
        crate::denial::refs::validate_content_ref(request_ref)?;
        if *index == INITIAL_COMMIT_INDEX || *index > snapshot.last_included_index {
            return Err(crate::denial::ReplicaError::Denied("Raft wire snapshot request index is invalid"));
        }
    }
    debug_assert!(snapshot.last_included_index > INITIAL_COMMIT_INDEX);
    debug_assert!(snapshot.last_included_term > INITIAL_TERM);
    Ok(())
}

fn validate_recovery(
    envelope: &ReplicaMessageEnvelope,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<()> {
    let message = &envelope.message;
    let (round_ref, from_index) = match message {
        Message::RecoveryQuery {
            round_ref, from_index, ..
        }
        | Message::RecoveryReport {
            round_ref, from_index, ..
        } => (round_ref, *from_index),
        Message::RequestVote { .. }
        | Message::VoteResponse { .. }
        | Message::PreVote { .. }
        | Message::PreVoteResponse { .. }
        | Message::AppendEntries { .. }
        | Message::AppendResponse { .. }
        | Message::ReadProbe { .. }
        | Message::ReadAcknowledgement { .. }
        | Message::InstallSnapshot { .. }
        | Message::SnapshotResponse { .. }
        | Message::RebuildRequired { .. }
        | Message::TimeoutNow { .. } => return Ok(()),
    };
    crate::denial::refs::validate_content_ref(round_ref)?;
    if from_index == 0 {
        return Err(crate::denial::ReplicaError::Denied("Raft recovery start index must be positive"));
    }
    if matches!(message, Message::RecoveryQuery {
        term: 0,
        is_barrier: true,
        ..
    }) {
        return Err(crate::denial::ReplicaError::Denied("Raft recovery barrier term must be positive"));
    }
    let Message::RecoveryReport {
        term,
        observation_ref,
        last_log_index,
        commit_index,
        entries,
        snapshot,
        ..
    } = message
    else {
        return Ok(());
    };
    crate::denial::refs::validate_content_ref(observation_ref)?;
    if commit_index > last_log_index || entries.len() > MAX_REPLICA_MESSAGE_ENTRIES {
        return Err(crate::denial::ReplicaError::Denied("Raft recovery commit or page bound is invalid"));
    }
    let boundary = match snapshot {
        Some(snapshot) => validate_recovery_snapshot(envelope, snapshot, identity)?,
        None => 0,
    };
    debug_assert!(commit_index <= last_log_index);
    debug_assert!(from_index > 0);
    validate_recovery_page(&RecoveryPage {
        term: *term,
        from_index,
        last_log_index: *last_log_index,
        boundary,
        entries,
    })
}

/// Check a recovery report's snapshot against its envelope; returns the snapshot boundary.
fn validate_recovery_snapshot(
    envelope: &ReplicaMessageEnvelope,
    snapshot: &ReplicaSnapshot,
    identity: &dyn crate::identity::ReplicaIdentity,
) -> crate::denial::Result<u64> {
    validate_snapshot(snapshot, identity)?;
    let Message::RecoveryReport {
        term,
        commit_index,
        config_epoch,
        fencing_epoch,
        ..
    } = &envelope.message
    else {
        return Err(crate::denial::ReplicaError::Denied("expected a recovery report"));
    };
    let has_epoch_mismatch = snapshot.group_binding_ref != envelope.group_binding_ref
        || snapshot.config_epoch != *config_epoch
        || snapshot.fencing_epoch != *fencing_epoch;
    let has_boundary_mismatch = snapshot.last_included_term > *term || snapshot.last_included_index > *commit_index;
    if has_epoch_mismatch || has_boundary_mismatch {
        return Err(crate::denial::ReplicaError::Denied(
            "Raft recovery snapshot binding, epochs, or boundary is invalid",
        ));
    }
    debug_assert_eq!(snapshot.group_binding_ref, envelope.group_binding_ref);
    debug_assert!(snapshot.last_included_index <= *commit_index);
    Ok(snapshot.last_included_index)
}

/// One page of a recovery report: the entries from `from_index` above the snapshot `boundary`.
struct RecoveryPage<'a> {
    term: u64,
    from_index: u64,
    last_log_index: u64,
    boundary: u64,
    entries: &'a [ReplicatedEntry],
}

fn validate_recovery_page(page: &RecoveryPage<'_>) -> crate::denial::Result<()> {
    let bound = u64::try_from(MAX_REPLICA_LOG_ENTRIES)
        .map_err(|_| crate::denial::ReplicaError::Overflow("Raft recovery log bound exceeds u64"))?;
    if page.last_log_index.saturating_sub(page.boundary) > bound {
        return Err(crate::denial::ReplicaError::Denied("Raft recovery log exceeds the bound"));
    }
    let start = page.from_index.max(
        page.boundary
            .checked_add(1)
            .ok_or(crate::denial::ReplicaError::Overflow("Raft recovery snapshot boundary overflow"))?,
    );
    let remaining = if start > page.last_log_index {
        0
    } else {
        page.last_log_index.saturating_sub(start).saturating_add(1)
    };
    let expected_len = usize::try_from(remaining)
        .map_err(|_| crate::denial::ReplicaError::Overflow("Raft recovery page span exceeds usize"))?
        .min(MAX_REPLICA_MESSAGE_ENTRIES);
    if page.entries.len() != expected_len {
        return Err(crate::denial::ReplicaError::Denied(
            "Raft recovery page is incomplete or exceeds the reported tail",
        ));
    }
    let mut expected = start;
    for entry in page.entries {
        if entry.index != expected || entry.term == 0 || entry.term > page.term {
            return Err(crate::denial::ReplicaError::Denied(
                "Raft recovery page is non-contiguous or uses an invalid term",
            ));
        }
        validate_entry_refs(entry)?;
        expected = expected.saturating_add(1);
    }
    debug_assert_eq!(page.entries.len(), expected_len);
    debug_assert!(expected >= start);
    Ok(())
}
