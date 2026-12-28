//! Leader election transitions for [`super::ReplicatedCoordinationState`].

use super::MAX_REPLICATED_RESOURCES;
use super::ReplicatedCoordinationState;
use super::error::ReplicatedCoordinationError;
use super::fencing::require_non_empty;
use super::types::RaftFenceToken;
use super::types::ReplicatedCoordinationOutcome;
use super::types::ReplicatedLeaderEntry;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// Canonical resource-key helper for leader-election fencing high-water marks.
pub fn election_resource_key(group: &str) -> String {
    format!("election:{group}")
}

impl ReplicatedCoordinationState {
    pub(super) fn apply_campaign_leader(
        &mut self,
        log_index: u64,
        term: u64,
        group: String,
        candidate: String,
        lease_ticks: u64,
        now_tick: u64,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        require_non_empty(&group, "election.group")?;
        require_non_empty(&candidate, "election.candidate")?;
        if lease_ticks == 0 {
            return Err(ReplicatedCoordinationError::InvalidField("election.lease_ticks"));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_expires_tick = now_tick
            .checked_add(lease_ticks)
            .ok_or(ReplicatedCoordinationError::InvalidField("election.lease_ticks"))?;

        if let Some(existing) = self.elections.get(&group)
            && existing.lease_expires_tick > now_tick
        {
            return Err(ReplicatedCoordinationError::LeaderHeldByOther {
                group,
                leader: existing.leader.clone(),
                lease_expires_tick: existing.lease_expires_tick,
            });
        }
        let live_elections = self
            .elections
            .iter()
            .filter(|(g, entry)| g.as_str() != group.as_str() && entry.lease_expires_tick > now_tick)
            .count();
        if live_elections >= MAX_REPLICATED_RESOURCES {
            return Err(ReplicatedCoordinationError::CapacityExceeded("elections"));
        }
        let next_seq = self.next_fence_sequence.max(1);
        next_seq.checked_add(1).ok_or(ReplicatedCoordinationError::SequenceOverflow)?;

        self.logical_tick = now_tick;
        self.reap_expired(now_tick);

        let resource = election_resource_key(&group);
        let fence = self.mint_fence(&resource, log_index, term)?;
        self.elections.insert(group.clone(), ReplicatedLeaderEntry {
            leader: candidate.clone(),
            fence,
            lease_expires_tick,
        });
        Ok(ReplicatedCoordinationOutcome::LeaderElected {
            group,
            leader: candidate,
            fence,
            lease_expires_tick,
        })
    }

    pub(super) fn apply_renew_leader(
        &mut self,
        group: String,
        leader: String,
        fence: RaftFenceToken,
        lease_ticks: u64,
        now_tick: u64,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        require_non_empty(&group, "election.group")?;
        require_non_empty(&leader, "election.leader")?;
        if lease_ticks == 0 {
            return Err(ReplicatedCoordinationError::InvalidField("election.lease_ticks"));
        }
        self.check_tick_monotonic(now_tick)?;
        let lease_expires_tick = now_tick
            .checked_add(lease_ticks)
            .ok_or(ReplicatedCoordinationError::InvalidField("election.lease_ticks"))?;

        let resource = election_resource_key(&group);
        self.check_exact_hwm(&resource, fence)?;

        let entry = self
            .elections
            .get(&group)
            .ok_or_else(|| ReplicatedCoordinationError::LeaderNotHeld(group.clone()))?;
        if entry.lease_expires_tick <= now_tick {
            return Err(ReplicatedCoordinationError::LeaderNotHeld(group));
        }
        if entry.fence != fence {
            return Err(ReplicatedCoordinationError::StaleFenceToken {
                resource,
                expected: entry.fence,
                presented: fence,
            });
        }
        if entry.leader != leader {
            return Err(ReplicatedCoordinationError::OwnerMismatch {
                expected: entry.leader.clone(),
                presented: leader,
            });
        }

        self.logical_tick = now_tick;
        self.reap_expired(now_tick);
        if let Some(live) = self.elections.get_mut(&group) {
            live.lease_expires_tick = lease_expires_tick;
        }
        Ok(ReplicatedCoordinationOutcome::LeaderElected {
            group,
            leader,
            fence,
            lease_expires_tick,
        })
    }

    pub(super) fn apply_step_down_leader(
        &mut self,
        group: String,
        leader: String,
        fence: RaftFenceToken,
    ) -> Result<ReplicatedCoordinationOutcome, ReplicatedCoordinationError> {
        require_non_empty(&group, "election.group")?;
        require_non_empty(&leader, "election.leader")?;
        let resource = election_resource_key(&group);
        self.check_exact_hwm(&resource, fence)?;

        let existing = self
            .elections
            .get(&group)
            .ok_or_else(|| ReplicatedCoordinationError::LeaderNotHeld(group.clone()))?;
        if existing.lease_expires_tick <= self.logical_tick {
            return Err(ReplicatedCoordinationError::LeaderNotHeld(group));
        }
        if existing.fence != fence {
            return Err(ReplicatedCoordinationError::StaleFenceToken {
                resource,
                expected: existing.fence,
                presented: fence,
            });
        }
        if existing.leader != leader {
            return Err(ReplicatedCoordinationError::OwnerMismatch {
                expected: existing.leader.clone(),
                presented: leader,
            });
        }
        self.elections.remove(&group);
        Ok(ReplicatedCoordinationOutcome::LeaderSteppedDown { group, leader, fence })
    }
}
