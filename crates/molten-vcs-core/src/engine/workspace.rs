//! Copy-on-write virtual agent workspace lease transitions for [`super::RepositoryStateMachine`].

use alloc::string::ToString;

pub(super) struct LeaseAcquireInput {
    pub workspace_id: alloc::string::String,
    pub repo: alloc::string::String,
    pub base_ref: alloc::string::String,
    pub base_commit: crate::model::ContentDigest,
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
    pub new_commit: crate::model::ContentDigest,
}

pub(super) fn acquire_lease(
    machine: &mut super::RepositoryStateMachine,
    input: LeaseAcquireInput,
) -> Result<super::ApplyOutcome, super::StateError> {
    let LeaseAcquireInput {
        workspace_id,
        repo,
        base_ref,
        base_commit,
        agent_id,
        now_tick,
        lease_ttl_ticks,
    } = input;
    crate::model::validate_identifier(crate::model::IdentifierKind("workspace_id"), &workspace_id)?;
    crate::model::validate_repo_name(&repo)?;
    crate::model::validate_ref_name(&base_ref)?;
    crate::model::validate_identifier(crate::model::IdentifierKind("agent_id"), &agent_id)?;
    if lease_ttl_ticks == 0 {
        return Err(super::StateError::InvalidLeaseTtl { workspace_id });
    }

    if let Some(existing) = machine.workspaces.get(&workspace_id)
        && existing.active
        && now_tick < existing.expires_at_tick
    {
        return Err(super::StateError::WorkspaceLeaseConflict {
            workspace_id,
            holder_agent_id: existing.agent_id.clone(),
        });
    }

    let fence_token = machine.next_fence_token.checked_add(1).ok_or_else(|| super::StateError::ArithmeticOverflow {
        field: "next_fence_token".to_string(),
    })?;
    let expires_at_tick =
        now_tick.checked_add(lease_ttl_ticks).ok_or_else(|| super::StateError::ArithmeticOverflow {
            field: "expires_at_tick".to_string(),
        })?;
    machine.next_fence_token = fence_token;
    machine.known_objects.insert(base_commit.clone());

    machine.workspaces.insert(workspace_id.clone(), super::VirtualWorkspaceLease {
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
    debug_assert!(expires_at_tick > now_tick);
    debug_assert!(machine.workspaces.contains_key(&workspace_id));
    Ok(super::ApplyOutcome::WorkspaceLeaseAcquired {
        workspace_id,
        fence_token,
        expires_at_tick,
    })
}

pub(super) fn flush_overlay(
    machine: &mut super::RepositoryStateMachine,
    input: OverlayFlushInput,
) -> Result<super::ApplyOutcome, super::StateError> {
    let OverlayFlushInput {
        workspace_id,
        agent_id,
        fence_token,
        now_tick,
        delta,
        new_commit,
    } = input;
    crate::model::validate_identifier(crate::model::IdentifierKind("workspace_id"), &workspace_id)?;
    crate::model::validate_identifier(crate::model::IdentifierKind("agent_id"), &agent_id)?;
    delta.validate()?;

    let Some(lease) = machine.workspaces.get_mut(&workspace_id) else {
        return Err(super::StateError::WorkspaceNotFound { workspace_id });
    };
    if !lease.active {
        return Err(super::StateError::WorkspaceInactive { workspace_id });
    }
    if lease.agent_id != agent_id {
        return Err(super::StateError::WorkspaceOwnerMismatch {
            workspace_id,
            expected_agent: lease.agent_id.clone(),
            actual_agent: agent_id,
        });
    }
    if lease.fence_token != fence_token {
        return Err(super::StateError::StaleFenceToken {
            workspace_id,
            expected: lease.fence_token,
            actual: fence_token,
        });
    }
    if now_tick >= lease.expires_at_tick {
        return Err(super::StateError::WorkspaceLeaseExpired {
            workspace_id,
            expires_at_tick: lease.expires_at_tick,
            now_tick,
        });
    }

    for entry in delta.upserts.values() {
        machine.known_objects.insert(entry.blob_digest.clone());
    }
    machine.known_objects.insert(new_commit.clone());
    lease.accumulated_delta = delta;
    lease.last_flush_commit = Some(new_commit.clone());
    debug_assert!(lease.active && now_tick < lease.expires_at_tick);
    debug_assert_eq!(lease.fence_token, fence_token);

    Ok(super::ApplyOutcome::WorkspaceOverlayFlushed {
        workspace_id,
        fence_token,
        new_commit,
    })
}

pub(super) struct LeaseReleaseInput {
    pub workspace_id: alloc::string::String,
    pub agent_id: alloc::string::String,
    pub fence_token: u64,
}

pub(super) fn release_lease(
    machine: &mut super::RepositoryStateMachine,
    input: LeaseReleaseInput,
) -> Result<super::ApplyOutcome, super::StateError> {
    let LeaseReleaseInput {
        workspace_id,
        agent_id,
        fence_token,
    } = input;
    crate::model::validate_identifier(crate::model::IdentifierKind("workspace_id"), &workspace_id)?;
    crate::model::validate_identifier(crate::model::IdentifierKind("agent_id"), &agent_id)?;

    let Some(lease) = machine.workspaces.get_mut(&workspace_id) else {
        return Err(super::StateError::WorkspaceNotFound { workspace_id });
    };
    if !lease.active {
        return Err(super::StateError::WorkspaceInactive { workspace_id });
    }
    if lease.agent_id != agent_id {
        return Err(super::StateError::WorkspaceOwnerMismatch {
            workspace_id,
            expected_agent: lease.agent_id.clone(),
            actual_agent: agent_id,
        });
    }
    if lease.fence_token != fence_token {
        return Err(super::StateError::StaleFenceToken {
            workspace_id,
            expected: lease.fence_token,
            actual: fence_token,
        });
    }
    lease.active = false;
    debug_assert!(!lease.active);
    debug_assert_eq!(lease.fence_token, fence_token);
    Ok(super::ApplyOutcome::WorkspaceLeaseReleased {
        workspace_id,
        fence_token,
    })
}

pub(super) fn expire_leases(machine: &mut super::RepositoryStateMachine, now_tick: u64) -> super::ApplyOutcome {
    let mut expired_workspace_ids = alloc::vec::Vec::with_capacity(machine.workspaces.len());
    for (workspace_id, lease) in &mut machine.workspaces {
        if lease.active && now_tick >= lease.expires_at_tick {
            lease.active = false;
            expired_workspace_ids.push(workspace_id.clone());
        }
    }
    super::ApplyOutcome::WorkspaceLeasesExpired { expired_workspace_ids }
}
