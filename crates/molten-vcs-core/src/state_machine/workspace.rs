//! Copy-on-write virtual agent workspace lease transitions for [`VcsStateMachine`].

use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;

use super::OverlayDelta;
use super::VcsApplyOutcome;
use super::VcsStateError;
use super::VcsStateMachine;
use super::VirtualWorkspaceLease;
use crate::model::VcsDigest;
use crate::model::validate_identifier;
use crate::model::validate_ref_name;
use crate::model::validate_repo_name;

pub(super) struct LeaseAcquireInput {
    pub workspace_id: String,
    pub repo: String,
    pub base_ref: String,
    pub base_commit: VcsDigest,
    pub agent_id: String,
    pub now_tick: u64,
    pub lease_ttl_ticks: u64,
}

pub(super) struct OverlayFlushInput {
    pub workspace_id: String,
    pub agent_id: String,
    pub fence_token: u64,
    pub now_tick: u64,
    pub delta: OverlayDelta,
    pub new_commit: VcsDigest,
}

impl VcsStateMachine {
    pub(super) fn apply_acquire_workspace_lease(
        &mut self,
        input: LeaseAcquireInput,
    ) -> Result<VcsApplyOutcome, VcsStateError> {
        let LeaseAcquireInput {
            workspace_id,
            repo,
            base_ref,
            base_commit,
            agent_id,
            now_tick,
            lease_ttl_ticks,
        } = input;
        validate_identifier("workspace_id", &workspace_id)?;
        validate_repo_name(&repo)?;
        validate_ref_name(&base_ref)?;
        validate_identifier("agent_id", &agent_id)?;
        if lease_ttl_ticks == 0 {
            return Err(VcsStateError::InvalidLeaseTtl { workspace_id });
        }

        if let Some(existing) = self.workspaces.get(&workspace_id)
            && existing.active
            && now_tick < existing.expires_at_tick
        {
            return Err(VcsStateError::WorkspaceLeaseConflict {
                workspace_id,
                holder_agent_id: existing.agent_id.clone(),
            });
        }

        let fence_token = self.next_fence_token.checked_add(1).ok_or_else(|| VcsStateError::ArithmeticOverflow {
            field: "next_fence_token".to_string(),
        })?;
        let expires_at_tick =
            now_tick.checked_add(lease_ttl_ticks).ok_or_else(|| VcsStateError::ArithmeticOverflow {
                field: "expires_at_tick".to_string(),
            })?;
        self.next_fence_token = fence_token;
        self.known_objects.insert(base_commit.clone());

        self.workspaces.insert(workspace_id.clone(), VirtualWorkspaceLease {
            workspace_id: workspace_id.clone(),
            repo,
            base_ref,
            base_commit,
            agent_id,
            fence_token,
            acquired_tick: now_tick,
            expires_at_tick,
            active: true,
            last_flush_commit: None,
            accumulated_delta: OverlayDelta::default(),
        });
        Ok(VcsApplyOutcome::WorkspaceLeaseAcquired {
            workspace_id,
            fence_token,
            expires_at_tick,
        })
    }

    pub(super) fn apply_flush_workspace_overlay(
        &mut self,
        input: OverlayFlushInput,
    ) -> Result<VcsApplyOutcome, VcsStateError> {
        let OverlayFlushInput {
            workspace_id,
            agent_id,
            fence_token,
            now_tick,
            delta,
            new_commit,
        } = input;
        validate_identifier("workspace_id", &workspace_id)?;
        validate_identifier("agent_id", &agent_id)?;
        delta.validate()?;

        let Some(lease) = self.workspaces.get_mut(&workspace_id) else {
            return Err(VcsStateError::WorkspaceNotFound { workspace_id });
        };
        if !lease.active {
            return Err(VcsStateError::WorkspaceInactive { workspace_id });
        }
        if lease.agent_id != agent_id {
            return Err(VcsStateError::WorkspaceOwnerMismatch {
                workspace_id,
                expected_agent: lease.agent_id.clone(),
                actual_agent: agent_id,
            });
        }
        if lease.fence_token != fence_token {
            return Err(VcsStateError::StaleFenceToken {
                workspace_id,
                expected: lease.fence_token,
                actual: fence_token,
            });
        }
        if now_tick >= lease.expires_at_tick {
            return Err(VcsStateError::WorkspaceLeaseExpired {
                workspace_id,
                expires_at_tick: lease.expires_at_tick,
                now_tick,
            });
        }

        for entry in delta.upserts.values() {
            self.known_objects.insert(entry.blob_digest.clone());
        }
        self.known_objects.insert(new_commit.clone());
        lease.accumulated_delta = delta;
        lease.last_flush_commit = Some(new_commit.clone());

        Ok(VcsApplyOutcome::WorkspaceOverlayFlushed {
            workspace_id,
            fence_token,
            new_commit,
        })
    }

    pub(super) fn apply_release_workspace_lease(
        &mut self,
        workspace_id: String,
        agent_id: String,
        fence_token: u64,
    ) -> Result<VcsApplyOutcome, VcsStateError> {
        validate_identifier("workspace_id", &workspace_id)?;
        validate_identifier("agent_id", &agent_id)?;

        let Some(lease) = self.workspaces.get_mut(&workspace_id) else {
            return Err(VcsStateError::WorkspaceNotFound { workspace_id });
        };
        if !lease.active {
            return Err(VcsStateError::WorkspaceInactive { workspace_id });
        }
        if lease.agent_id != agent_id {
            return Err(VcsStateError::WorkspaceOwnerMismatch {
                workspace_id,
                expected_agent: lease.agent_id.clone(),
                actual_agent: agent_id,
            });
        }
        if lease.fence_token != fence_token {
            return Err(VcsStateError::StaleFenceToken {
                workspace_id,
                expected: lease.fence_token,
                actual: fence_token,
            });
        }
        lease.active = false;
        Ok(VcsApplyOutcome::WorkspaceLeaseReleased {
            workspace_id,
            fence_token,
        })
    }

    pub(super) fn apply_expire_workspace_leases(&mut self, now_tick: u64) -> VcsApplyOutcome {
        let mut expired_workspace_ids = Vec::with_capacity(self.workspaces.len());
        for (workspace_id, lease) in &mut self.workspaces {
            if lease.active && now_tick >= lease.expires_at_tick {
                lease.active = false;
                expired_workspace_ids.push(workspace_id.clone());
            }
        }
        VcsApplyOutcome::WorkspaceLeasesExpired { expired_workspace_ids }
    }
}
