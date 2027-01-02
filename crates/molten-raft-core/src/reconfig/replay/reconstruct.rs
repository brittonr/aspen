//! Deterministic membership reconstruction from a snapshot boundary configuration PLUS every
//! configuration entry in the retained log suffix.
// r[impl molten.consensus.dynamic_membership_and_multiraft]

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Result of deterministically folding `snapshot_boundary` + `retained_suffix_configs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconstructedMembership {
    pub committed_config: super::types::MembershipConfig,
    pub active_config: super::types::MembershipConfig,
    pub pending: Option<super::types::PendingConfigChange>,
    pub last_config_log_index: u64,
}

/// Reconstruct effective and committed membership deterministically from `snapshot_boundary` PLUS
/// every configuration entry in `retained_suffix_configs` whose `log_index` exceeds
/// `snapshot_boundary.last_included_index`.
///
/// Enforces:
/// - valid snapshot boundary configuration (`config_epoch >= 1`, valid canonical `config_ref`),
/// - strictly monotonic suffix log indices and `config_epoch` increments,
/// - valid single-server §4.1 transitions with distinct canonical `config_ref`s,
/// - at most one uncommitted configuration entry (`log_index > commit_index`).
pub fn reconstruct_from_snapshot_and_suffix(
    snapshot_boundary: &super::types::SnapshotConfigBoundary,
    retained_suffix_configs: &[super::types::ConfigLogEntry],
    commit_index: u64,
    min_safe_voters: u32,
) -> Result<ReconstructedMembership, super::fault::ReconfigError> {
    super::checks::validate_membership_config(&snapshot_boundary.config, min_safe_voters)?;
    let mut committed_config = snapshot_boundary.config.clone();
    let mut active_config = snapshot_boundary.config.clone();
    let mut pending: Option<super::types::PendingConfigChange> = None;
    let mut last_index = snapshot_boundary.last_included_index;

    for entry in retained_suffix_configs {
        if entry.log_index == 0 || entry.log_index <= last_index {
            return Err(super::fault::ReconfigError::LogIndexNotMonotonic {
                last_index,
                proposed_index: entry.log_index,
            });
        }
        if snapshot_boundary.last_included_index == 0
            && entry.config.config_epoch <= snapshot_boundary.config.config_epoch
        {
            pending = verify_bootstrap_suffix_entry(snapshot_boundary, entry, commit_index, min_safe_voters)?;
            last_index = entry.log_index;
            continue;
        }
        if let Some(existing_pending) = &pending {
            return Err(super::fault::ReconfigError::PendingChangeInFlight {
                pending_index: existing_pending.log_index,
                pending_term: existing_pending.term,
            });
        }
        active_config = verify_suffix_step(&active_config, entry, min_safe_voters)?;
        last_index = entry.log_index;
        if entry.log_index <= commit_index {
            committed_config = active_config.clone();
        } else {
            pending = Some(super::types::PendingConfigChange {
                log_index: entry.log_index,
                term: entry.term,
                config_epoch: active_config.config_epoch,
                config_ref: active_config.config_ref.clone(),
                change: entry.change.clone(),
            });
        }
    }

    debug_assert!(last_index >= snapshot_boundary.last_included_index);
    debug_assert!(active_config.config_epoch >= committed_config.config_epoch);
    Ok(ReconstructedMembership {
        committed_config,
        active_config,
        pending,
        last_config_log_index: last_index,
    })
}

fn verify_bootstrap_suffix_entry(
    snapshot_boundary: &super::types::SnapshotConfigBoundary,
    entry: &super::types::ConfigLogEntry,
    commit_index: u64,
    min_safe_voters: u32,
) -> Result<Option<super::types::PendingConfigChange>, super::fault::ReconfigError> {
    super::checks::validate_membership_config(&entry.config, min_safe_voters)?;
    if entry.config.config_epoch == snapshot_boundary.config.config_epoch && entry.config != snapshot_boundary.config {
        return Err(super::fault::ReconfigError::ConfigPayloadMismatch {
            log_index: entry.log_index,
        });
    }
    if entry.log_index > commit_index && entry.config.config_epoch == snapshot_boundary.config.config_epoch {
        return Ok(Some(super::types::PendingConfigChange {
            log_index: entry.log_index,
            term: entry.term,
            config_epoch: entry.config.config_epoch,
            config_ref: entry.config.config_ref.clone(),
            change: entry.change.clone(),
        }));
    }
    Ok(None)
}

fn verify_suffix_step(
    active_config: &super::types::MembershipConfig,
    entry: &super::types::ConfigLogEntry,
    min_safe_voters: u32,
) -> Result<super::types::MembershipConfig, super::fault::ReconfigError> {
    super::checks::check_config_ref(&entry.config.config_ref)?;
    if entry.config.config_ref == active_config.config_ref {
        return Err(super::fault::ReconfigError::DuplicateConfigRef {
            config_ref: entry.config.config_ref.clone(),
        });
    }
    let expected_epoch = active_config.config_epoch.checked_add(1).ok_or(super::fault::ReconfigError::EpochOverflow)?;
    if entry.config.config_epoch != expected_epoch {
        return Err(super::fault::ReconfigError::NonMonotonicConfigEpoch {
            expected: expected_epoch,
            actual: entry.config.config_epoch,
        });
    }
    super::checks::validate_change_against_config(active_config, min_safe_voters, None, &entry.change)?;
    let expected_config = super::checks::apply_change_to_config(
        active_config,
        &entry.change,
        expected_epoch,
        entry.config.config_ref.clone(),
    );
    if entry.config != expected_config {
        return Err(super::fault::ReconfigError::ConfigPayloadMismatch {
            log_index: entry.log_index,
        });
    }
    debug_assert_eq!(entry.config.config_epoch, expected_epoch);
    debug_assert_ne!(entry.config.config_ref, active_config.config_ref);
    Ok(entry.config.clone())
}

/// Compute the exact [`super::types::MembershipConfig`] effective at `target_index` (`>=
/// snapshot_boundary.last_included_index`) by folding `snapshot_boundary` and every suffix config
/// entry with `log_index <= target_index`.
pub fn config_at_index(
    snapshot_boundary: &super::types::SnapshotConfigBoundary,
    retained_suffix_configs: &[super::types::ConfigLogEntry],
    target_index: u64,
    min_safe_voters: u32,
) -> Result<super::types::MembershipConfig, super::fault::ReconfigError> {
    if target_index < snapshot_boundary.last_included_index {
        return Err(super::fault::ReconfigError::SnapshotBoundaryMismatch {
            detail: "target index precedes snapshot boundary",
        });
    }
    let prefix: Vec<super::types::ConfigLogEntry> =
        retained_suffix_configs.iter().filter(|entry| entry.log_index <= target_index).cloned().collect();
    let reconstructed =
        reconstruct_from_snapshot_and_suffix(snapshot_boundary, &prefix, target_index, min_safe_voters)?;
    Ok(reconstructed.active_config)
}
