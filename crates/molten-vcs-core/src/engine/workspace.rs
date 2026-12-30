//! Copy-on-write virtual agent workspace lease transitions for [`super::VcsStateMachine`].

use alloc::string::ToString;

pub(super) struct LeaseAcquireInput {
    pub workspace_id: alloc::string::String,
    pub repo: alloc::string::String,
    pub base_ref: alloc::string::String,
    pub base_commit: crate::model::VcsDigest,
    pub agent_id: alloc::string::String,
    pub now_tick: u64,
    pub lease_ttl_ticks: u64,
}

pub(super) struct OverlayFlushInput {
    pub workspace_id: alloc::string::String,
    pub agent_id: alloc::string::String,
    pub fence_token: u64,
    pub now_tick: u64,
    pub delta: super::OverlayDelta,
    pub new_commit: crate::model::VcsDigest,
}

impl super::VcsStateMachine {
    pub(super) fn apply_acquire_workspace_lease(
        &mut self,
        input: LeaseAcquireInput,
    ) -> Result<super::VcsApplyOutcome, super::VcsStateError> {
        let LeaseAcquireInput {
            workspace_id,
            repo,
            base_ref,
            base_commit,
            agent_id,
            now_tick,
            lease_ttl_ticks,
        } = input;
        crate::model::validate_identifier("workspace_id", &workspace_id)?;
        crate::model::validate_repo_name(&repo)?;
        crate::model::validate_ref_name(&base_ref)?;
        crate::model::validate_identifier("agent_id", &agent_id)?;
        if lease_ttl_ticks == 0 {
            return Err(super::VcsStateError::InvalidLeaseTtl { workspace_id });
        }

        if let Some(existing) = self.workspaces.get(&workspace_id)
            && existing.active
            && now_tick < existing.expires_at_tick
        {
            return Err(super::VcsStateError::WorkspaceLeaseConflict {
                workspace_id,
                holder_agent_id: existing.agent_id.clone(),
            });
        }

        let fence_token =
            self.next_fence_token.checked_add(1).ok_or_else(|| super::VcsStateError::ArithmeticOverflow {
                field: "next_fence_token".to_string(),
            })?;
        let expires_at_tick =
            now_tick.checked_add(lease_ttl_ticks).ok_or_else(|| super::VcsStateError::ArithmeticOverflow {
                field: "expires_at_tick".to_string(),
            })?;
        self.next_fence_token = fence_token;
        self.known_objects.insert(base_commit.clone());

        self.workspaces.insert(workspace_id.clone(), super::VirtualWorkspaceLease {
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
            accumulated_delta: super::OverlayDelta::default(),
        });
        Ok(super::VcsApplyOutcome::WorkspaceLeaseAcquired {
            workspace_id,
            fence_token,
            expires_at_tick,
        })
    }

    pub(super) fn apply_flush_workspace_overlay(
        &mut self,
        input: OverlayFlushInput,
    ) -> Result<super::VcsApplyOutcome, super::VcsStateError> {
        let OverlayFlushInput {
            workspace_id,
            agent_id,
            fence_token,
            now_tick,
            delta,
            new_commit,
        } = input;
        crate::model::validate_identifier("workspace_id", &workspace_id)?;
        crate::model::validate_identifier("agent_id", &agent_id)?;
        delta.validate()?;

        let Some(lease) = self.workspaces.get_mut(&workspace_id) else {
            return Err(super::VcsStateError::WorkspaceNotFound { workspace_id });
        };
        if !lease.active {
            return Err(super::VcsStateError::WorkspaceInactive { workspace_id });
        }
        if lease.agent_id != agent_id {
            return Err(super::VcsStateError::WorkspaceOwnerMismatch {
                workspace_id,
                expected_agent: lease.agent_id.clone(),
                actual_agent: agent_id,
            });
        }
        if lease.fence_token != fence_token {
            return Err(super::VcsStateError::StaleFenceToken {
                workspace_id,
                expected: lease.fence_token,
                actual: fence_token,
            });
        }
        if now_tick >= lease.expires_at_tick {
            return Err(super::VcsStateError::WorkspaceLeaseExpired {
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

        Ok(super::VcsApplyOutcome::WorkspaceOverlayFlushed {
            workspace_id,
            fence_token,
            new_commit,
        })
    }

    pub(super) fn apply_release_workspace_lease(
        &mut self,
        workspace_id: alloc::string::String,
        agent_id: alloc::string::String,
        fence_token: u64,
    ) -> Result<super::VcsApplyOutcome, super::VcsStateError> {
        crate::model::validate_identifier("workspace_id", &workspace_id)?;
        crate::model::validate_identifier("agent_id", &agent_id)?;

        let Some(lease) = self.workspaces.get_mut(&workspace_id) else {
            return Err(super::VcsStateError::WorkspaceNotFound { workspace_id });
        };
        if !lease.active {
            return Err(super::VcsStateError::WorkspaceInactive { workspace_id });
        }
        if lease.agent_id != agent_id {
            return Err(super::VcsStateError::WorkspaceOwnerMismatch {
                workspace_id,
                expected_agent: lease.agent_id.clone(),
                actual_agent: agent_id,
            });
        }
        if lease.fence_token != fence_token {
            return Err(super::VcsStateError::StaleFenceToken {
                workspace_id,
                expected: lease.fence_token,
                actual: fence_token,
            });
        }
        lease.active = false;
        Ok(super::VcsApplyOutcome::WorkspaceLeaseReleased {
            workspace_id,
            fence_token,
        })
    }

    pub(super) fn apply_expire_workspace_leases(&mut self, now_tick: u64) -> super::VcsApplyOutcome {
        let mut expired_workspace_ids = alloc::vec::Vec::with_capacity(self.workspaces.len());
        for (workspace_id, lease) in &mut self.workspaces {
            if lease.active && now_tick >= lease.expires_at_tick {
                lease.active = false;
                expired_workspace_ids.push(workspace_id.clone());
            }
        }
        super::VcsApplyOutcome::WorkspaceLeasesExpired { expired_workspace_ids }
    }
}
