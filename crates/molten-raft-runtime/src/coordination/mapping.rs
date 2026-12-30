//! Conversions between wire coordination commands/outcomes and
//! `molten-coordination-core::replicated` domain types.
// r[impl molten.coordination.replicated_raft_backend]

fn map_lock_and_semaphore_command(
    cmd: super::types::CoordinationCommand,
) -> Result<molten_coordination_core::replicated::ReplicatedCoordinationCommand, super::types::CoordinationCommand> {
    match cmd {
        super::types::CoordinationCommand::AcquireLock {
            key,
            owner,
            lease_ticks,
            now_tick,
        } => Ok(molten_coordination_core::replicated::ReplicatedCoordinationCommand::AcquireLock {
            key,
            owner,
            lease_ticks,
            now_tick,
        }),
        super::types::CoordinationCommand::RenewLock {
            key,
            owner,
            fence,
            lease_ticks,
            now_tick,
        } => Ok(molten_coordination_core::replicated::ReplicatedCoordinationCommand::RenewLock {
            key,
            owner,
            fence: molten_coordination_core::replicated::RaftFenceToken::from(fence),
            lease_ticks,
            now_tick,
        }),
        super::types::CoordinationCommand::ReleaseLock { key, owner, fence } => {
            Ok(molten_coordination_core::replicated::ReplicatedCoordinationCommand::ReleaseLock {
                key,
                owner,
                fence: molten_coordination_core::replicated::RaftFenceToken::from(fence),
            })
        }
        super::types::CoordinationCommand::CreateSemaphore { key, capacity } => {
            Ok(molten_coordination_core::replicated::ReplicatedCoordinationCommand::CreateSemaphore { key, capacity })
        }
        super::types::CoordinationCommand::AcquireSemaphore {
            key,
            holder,
            permits,
            lease_ticks,
            now_tick,
        } => Ok(molten_coordination_core::replicated::ReplicatedCoordinationCommand::AcquireSemaphore {
            key,
            holder,
            permits,
            lease_ticks,
            now_tick,
        }),
        super::types::CoordinationCommand::ReleaseSemaphore { key, holder, fence } => {
            Ok(molten_coordination_core::replicated::ReplicatedCoordinationCommand::ReleaseSemaphore {
                key,
                holder,
                fence: molten_coordination_core::replicated::RaftFenceToken::from(fence),
            })
        }
        other => Err(other),
    }
}

pub(super) fn map_to_core_command(
    cmd: super::types::CoordinationCommand,
) -> molten_coordination_core::replicated::ReplicatedCoordinationCommand {
    let remaining = match map_lock_and_semaphore_command(cmd) {
        Ok(mapped) => return mapped,
        Err(remaining) => remaining,
    };
    match remaining {
        super::types::CoordinationCommand::CounterAdd {
            key,
            delta,
            fence_resource,
        } => molten_coordination_core::replicated::ReplicatedCoordinationCommand::CounterAdd {
            key,
            delta,
            fence_resource: fence_resource
                .map(|(res, tok)| (res, molten_coordination_core::replicated::RaftFenceToken::from(tok))),
        },
        super::types::CoordinationCommand::CounterCompareAndSwap { key, expected, next } => {
            molten_coordination_core::replicated::ReplicatedCoordinationCommand::CounterCompareAndSwap {
                key,
                expected,
                next,
            }
        }
        super::types::CoordinationCommand::CampaignLeader {
            group,
            candidate,
            lease_ticks,
            now_tick,
        } => molten_coordination_core::replicated::ReplicatedCoordinationCommand::CampaignLeader {
            group,
            candidate,
            lease_ticks,
            now_tick,
        },
        super::types::CoordinationCommand::RenewLeader {
            group,
            leader,
            fence,
            lease_ticks,
            now_tick,
        } => molten_coordination_core::replicated::ReplicatedCoordinationCommand::RenewLeader {
            group,
            leader,
            fence: molten_coordination_core::replicated::RaftFenceToken::from(fence),
            lease_ticks,
            now_tick,
        },
        super::types::CoordinationCommand::StepDownLeader { group, leader, fence } => {
            molten_coordination_core::replicated::ReplicatedCoordinationCommand::StepDownLeader {
                group,
                leader,
                fence: molten_coordination_core::replicated::RaftFenceToken::from(fence),
            }
        }
        super::types::CoordinationCommand::ExpireTick { now_tick } => {
            molten_coordination_core::replicated::ReplicatedCoordinationCommand::ExpireTick { now_tick }
        }
        _ => molten_coordination_core::replicated::ReplicatedCoordinationCommand::ExpireTick { now_tick: 0 },
    }
}

fn to_wire_fence(fence: molten_coordination_core::replicated::RaftFenceToken) -> super::types::WireFenceToken {
    super::types::WireFenceToken::from(fence)
}

fn lock_granted_outcome(
    key: String,
    owner: String,
    fence: molten_coordination_core::replicated::RaftFenceToken,
    lease_expires_tick: u64,
) -> super::outcomes::CoordinationOutcome {
    super::outcomes::CoordinationOutcome::LockGranted {
        key,
        owner,
        fence: to_wire_fence(fence),
        lease_expires_tick,
    }
}

fn leader_elected_outcome(
    group: String,
    leader: String,
    fence: molten_coordination_core::replicated::RaftFenceToken,
    lease_expires_tick: u64,
) -> super::outcomes::CoordinationOutcome {
    super::outcomes::CoordinationOutcome::LeaderElected {
        group,
        leader,
        fence: to_wire_fence(fence),
        lease_expires_tick,
    }
}

pub(super) fn map_core_outcome(
    outcome: molten_coordination_core::replicated::ReplicatedCoordinationOutcome,
) -> super::outcomes::CoordinationOutcome {
    match outcome {
        molten_coordination_core::replicated::ReplicatedCoordinationOutcome::LockGranted {
            key,
            owner,
            fence,
            lease_expires_tick,
        } => lock_granted_outcome(key, owner, fence, lease_expires_tick),
        molten_coordination_core::replicated::ReplicatedCoordinationOutcome::LockReleased { key, owner, fence } => {
            super::outcomes::CoordinationOutcome::LockReleased {
                key,
                owner,
                fence: to_wire_fence(fence),
            }
        }
        molten_coordination_core::replicated::ReplicatedCoordinationOutcome::TickExpired(summary) => {
            super::outcomes::CoordinationOutcome::TickExpired {
                now_tick: summary.now_tick,
                total_expired: summary.total_expired(),
            }
        }
        molten_coordination_core::replicated::ReplicatedCoordinationOutcome::SemaphoreConfigured { key, capacity } => {
            super::outcomes::CoordinationOutcome::SemaphoreConfigured { key, capacity }
        }
        molten_coordination_core::replicated::ReplicatedCoordinationOutcome::SemaphoreGranted {
            key,
            holder,
            permits,
            fence,
            lease_expires_tick,
        } => super::outcomes::CoordinationOutcome::SemaphoreGranted {
            key,
            holder,
            permits,
            fence: to_wire_fence(fence),
            lease_expires_tick,
        },
        molten_coordination_core::replicated::ReplicatedCoordinationOutcome::SemaphoreReleased {
            key,
            holder,
            fence,
        } => super::outcomes::CoordinationOutcome::SemaphoreReleased {
            key,
            holder,
            fence: to_wire_fence(fence),
        },
        molten_coordination_core::replicated::ReplicatedCoordinationOutcome::CounterUpdated { key, value } => {
            super::outcomes::CoordinationOutcome::CounterUpdated { key, value }
        }
        molten_coordination_core::replicated::ReplicatedCoordinationOutcome::LeaderElected {
            group,
            leader,
            fence,
            lease_expires_tick,
        } => leader_elected_outcome(group, leader, fence, lease_expires_tick),
        molten_coordination_core::replicated::ReplicatedCoordinationOutcome::LeaderSteppedDown {
            group,
            leader,
            fence,
        } => super::outcomes::CoordinationOutcome::LeaderSteppedDown {
            group,
            leader,
            fence: to_wire_fence(fence),
        },
    }
}

pub(super) fn map_core_error(
    err: molten_coordination_core::replicated::ReplicatedCoordinationError,
) -> super::outcomes::CoordinationDenial {
    match err {
        molten_coordination_core::replicated::ReplicatedCoordinationError::LockHeldByOther {
            key,
            holder,
            lease_expires_tick,
        } => super::outcomes::CoordinationDenial::LockHeld {
            key,
            holder,
            expires_tick: lease_expires_tick,
        },
        molten_coordination_core::replicated::ReplicatedCoordinationError::StaleFenceToken {
            resource,
            expected,
            presented,
        } => super::outcomes::CoordinationDenial::StaleFenceToken {
            resource,
            presented: super::types::WireFenceToken::from(presented),
            highest_known: super::types::WireFenceToken::from(expected),
        },
        molten_coordination_core::replicated::ReplicatedCoordinationError::OwnerMismatch { expected, presented } => {
            super::outcomes::CoordinationDenial::OwnerMismatch {
                resource: "coordination".to_owned(),
                expected,
                presented,
            }
        }
        other => super::outcomes::CoordinationDenial::Rejected(other.to_string()),
    }
}
