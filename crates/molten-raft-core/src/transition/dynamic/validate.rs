//! Validation helpers for `live-raft-dynamic-v1` replica state and dynamic message payloads.
// r[impl molten.consensus.dynamic_membership_and_multiraft]

use super::super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Validate a `live-raft-dynamic-v1` replica's membership, snapshot boundary, and config log
/// invariants.
pub(in crate::transition) fn validate_dynamic_state(state: &ReplicaState) -> crate::denial::Result<()> {
    let Some(dynamic) = state.dynamic_membership.as_ref() else {
        return Err(crate::denial::ReplicaError::Denied("dynamic Raft state lacks dynamic membership tracker"));
    };
    if !state.engine_profile.admits_voting_count(dynamic.voting_count()) {
        return Err(crate::denial::ReplicaError::Denied("dynamic Raft voting count is outside admitted range"));
    }
    if state.membership != dynamic.active_config().to_static_membership() {
        return Err(crate::denial::ReplicaError::Denied(
            "dynamic Raft projected membership diverges from active MembershipConfig",
        ));
    }
    for entry in state.log.iter().filter(|entry| entry.is_config_change()) {
        let Some(cfg) = dynamic.config_log().get(&entry.index) else {
            return Err(crate::denial::ReplicaError::Denied(
                "dynamic Raft log config entry lacks corresponding MembershipConfig",
            ));
        };
        if cfg.term != entry.term || cfg.config.config_ref != entry.command_ref {
            return Err(crate::denial::ReplicaError::Denied(
                "dynamic Raft log config entry disagrees with MembershipConfig payload",
            ));
        }
    }
    debug_assert!(state.engine_profile.admits_voting_count(dynamic.voting_count()));
    debug_assert_eq!(state.membership, dynamic.active_config().to_static_membership());
    validate_dynamic_snapshot_boundary(state, dynamic.snapshot_boundary())
}

fn snapshot_matches_boundary(snapshot: &ReplicaSnapshot, boundary: &crate::reconfig::SnapshotConfigBoundary) -> bool {
    let has_same_position = snapshot.last_included_index == boundary.last_included_index
        && snapshot.last_included_term == boundary.last_included_term;
    let has_same_config =
        snapshot.config_epoch == boundary.config.config_epoch && snapshot.membership_ref == boundary.config.config_ref;
    has_same_position && has_same_config
}

fn validate_dynamic_snapshot_boundary(
    state: &ReplicaState,
    boundary: &crate::reconfig::SnapshotConfigBoundary,
) -> crate::denial::Result<()> {
    match &state.snapshot {
        Some(snapshot) => {
            if !snapshot_matches_boundary(snapshot, boundary) {
                return Err(crate::denial::ReplicaError::Denied(
                    "dynamic Raft snapshot disagrees with SnapshotConfigBoundary",
                ));
            }
        }
        None => {
            if boundary.last_included_index != INITIAL_COMMIT_INDEX || boundary.last_included_term != INITIAL_TERM {
                return Err(crate::denial::ReplicaError::Denied(
                    "dynamic Raft snapshot boundary requires a retained snapshot",
                ));
            }
        }
    }
    Ok(())
}

/// Validate that a [`ReplicaEvent::DynamicMessage`] attaches payloads strictly matching its
/// [`Message`] variant.
pub(super) fn validate_dynamic_message_payload(
    message: &Message,
    config_entries: &[crate::reconfig::ConfigLogEntry],
    snapshot_config: Option<&crate::reconfig::SnapshotConfigBoundary>,
) -> crate::denial::Result<()> {
    match message {
        Message::AppendEntries { entries, .. } => {
            validate_append_entries_config_payload(entries, config_entries, snapshot_config)
        }
        Message::InstallSnapshot { snapshot, .. } => {
            validate_install_snapshot_config_payload(snapshot, config_entries, snapshot_config)
        }
        Message::RecoveryQuery { .. }
        | Message::RecoveryReport { .. }
        | Message::RequestVote { .. }
        | Message::VoteResponse { .. }
        | Message::PreVote { .. }
        | Message::PreVoteResponse { .. }
        | Message::AppendResponse { .. }
        | Message::ReadProbe { .. }
        | Message::ReadAcknowledgement { .. }
        | Message::SnapshotResponse { .. }
        | Message::RebuildRequired { .. }
        | Message::TimeoutNow { .. } => {
            if !config_entries.is_empty() || snapshot_config.is_some() {
                return Err(crate::denial::ReplicaError::Denied(
                    "unexpected dynamic membership payload on non-log/snapshot Raft message",
                ));
            }
            Ok(())
        }
    }
}

fn validate_append_entries_config_payload(
    entries: &[ReplicatedEntry],
    config_entries: &[crate::reconfig::ConfigLogEntry],
    snapshot_config: Option<&crate::reconfig::SnapshotConfigBoundary>,
) -> crate::denial::Result<()> {
    if snapshot_config.is_some() {
        return Err(crate::denial::ReplicaError::Denied(
            "AppendEntries dynamic message cannot carry a snapshot config boundary",
        ));
    }
    let expected_count = entries.iter().filter(|entry| entry.is_config_change()).count();
    if config_entries.len() != expected_count {
        return Err(crate::denial::ReplicaError::Denied(
            "dynamic AppendEntries config payload count does not match log config entries",
        ));
    }
    for entry in entries.iter().filter(|entry| entry.is_config_change()) {
        let is_matched = config_entries.iter().any(|cfg| {
            cfg.log_index == entry.index && cfg.term == entry.term && cfg.config.config_ref == entry.command_ref
        });
        if !is_matched {
            return Err(crate::denial::ReplicaError::Denied(
                "dynamic AppendEntries config payload does not match log entry",
            ));
        }
    }
    debug_assert!(snapshot_config.is_none());
    debug_assert_eq!(config_entries.len(), expected_count);
    Ok(())
}

fn validate_install_snapshot_config_payload(
    snapshot: &ReplicaSnapshot,
    config_entries: &[crate::reconfig::ConfigLogEntry],
    snapshot_config: Option<&crate::reconfig::SnapshotConfigBoundary>,
) -> crate::denial::Result<()> {
    if !config_entries.is_empty() {
        return Err(crate::denial::ReplicaError::Denied(
            "InstallSnapshot dynamic message cannot carry log config entries",
        ));
    }
    let Some(boundary) = snapshot_config else {
        return Err(crate::denial::ReplicaError::Denied(
            "InstallSnapshot dynamic message requires a SnapshotConfigBoundary",
        ));
    };
    if !snapshot_matches_boundary(snapshot, boundary) {
        return Err(crate::denial::ReplicaError::Denied(
            "InstallSnapshot SnapshotConfigBoundary disagrees with snapshot header",
        ));
    }
    Ok(())
}
