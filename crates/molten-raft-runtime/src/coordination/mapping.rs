//! Conversions between wire coordination commands/outcomes and
//! `molten-coordination-core::replicated` domain types.
// r[impl molten.coordination.replicated_raft_backend]

fn map_lock_and_semaphore_command(
    cmd: super::types::CoordinationCommand,
) -> Result<molten_coordination_core::replicated::ReplicatedControlCommand, super::types::CoordinationCommand> {
    match cmd {
        super::types::CoordinationCommand::AcquireLock {
            key,
            owner,
            lease_ticks,
            now_tick,
        } => Ok(molten_coordination_core::replicated::ReplicatedControlCommand::AcquireLock {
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
        } => Ok(molten_coordination_core::replicated::ReplicatedControlCommand::RenewLock {
            key,
            owner,
            fence: molten_coordination_core::replicated::RaftFenceToken::from(fence),
            lease_ticks,
            now_tick,
        }),
        super::types::CoordinationCommand::ReleaseLock { key, owner, fence } => {
            Ok(molten_coordination_core::replicated::ReplicatedControlCommand::ReleaseLock {
                key,
                owner,
                fence: molten_coordination_core::replicated::RaftFenceToken::from(fence),
            })
        }
        super::types::CoordinationCommand::CreateSemaphore { key, max_permits } => {
            Ok(molten_coordination_core::replicated::ReplicatedControlCommand::CreateSemaphore { key, max_permits })
        }
        super::types::CoordinationCommand::AcquireSemaphore {
            key,
            holder,
            permits,
            lease_ticks,
            now_tick,
        } => Ok(molten_coordination_core::replicated::ReplicatedControlCommand::AcquireSemaphore {
            key,
            holder,
            permits,
            lease_ticks,
            now_tick,
        }),
        super::types::CoordinationCommand::ReleaseSemaphore { key, holder, fence } => {
            Ok(molten_coordination_core::replicated::ReplicatedControlCommand::ReleaseSemaphore {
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
) -> molten_coordination_core::replicated::ReplicatedControlCommand {
    let remaining = match map_lock_and_semaphore_command(cmd) {
        Ok(mapped) => return mapped,
        Err(remaining) => remaining,
    };
    let mapped = match remaining {
        super::types::CoordinationCommand::CounterAdd {
            key,
            delta,
            fence_resource,
        } => molten_coordination_core::replicated::ReplicatedControlCommand::CounterAdd {
            key,
            delta,
            fence_resource: fence_resource
                .map(|(res, tok)| (res, molten_coordination_core::replicated::RaftFenceToken::from(tok))),
        },
        super::types::CoordinationCommand::CounterCompareAndSwap { key, expected, next } => {
            molten_coordination_core::replicated::ReplicatedControlCommand::CounterCompareAndSwap {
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
        } => molten_coordination_core::replicated::ReplicatedControlCommand::CampaignLeader {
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
        } => molten_coordination_core::replicated::ReplicatedControlCommand::RenewLeader {
            group,
            leader,
            fence: molten_coordination_core::replicated::RaftFenceToken::from(fence),
            lease_ticks,
            now_tick,
        },
        super::types::CoordinationCommand::StepDownLeader { group, leader, fence } => {
            molten_coordination_core::replicated::ReplicatedControlCommand::StepDownLeader {
                group,
                leader,
                fence: molten_coordination_core::replicated::RaftFenceToken::from(fence),
            }
        }
        super::types::CoordinationCommand::ExpireTick { now_tick } => {
            molten_coordination_core::replicated::ReplicatedControlCommand::ExpireTick { now_tick }
        }
        _ => molten_coordination_core::replicated::ReplicatedControlCommand::ExpireTick { now_tick: 0 },
    };
    debug_assert!(!matches!(
        mapped,
        molten_coordination_core::replicated::ReplicatedControlCommand::AcquireLock { .. }
    ));
    debug_assert!(!matches!(
        mapped,
        molten_coordination_core::replicated::ReplicatedControlCommand::AcquireSemaphore { .. }
    ));
    mapped
}

fn to_wire_fence(fence: molten_coordination_core::replicated::RaftFenceToken) -> super::types::WireFenceToken {
    super::types::WireFenceToken::from(fence)
}

struct LockGrantFields {
    key: String,
    owner: String,
    fence: molten_coordination_core::replicated::RaftFenceToken,
    lease_expires_tick: u64,
}

fn lock_granted_outcome(fields: LockGrantFields) -> super::outcomes::CoordinationOutcome {
    super::outcomes::CoordinationOutcome::LockGranted {
        key: fields.key,
        owner: fields.owner,
        fence: to_wire_fence(fields.fence),
        lease_expires_tick: fields.lease_expires_tick,
    }
}

struct LeaderElectionFields {
    group: String,
    leader: String,
    fence: molten_coordination_core::replicated::RaftFenceToken,
    lease_expires_tick: u64,
}

fn leader_elected_outcome(fields: LeaderElectionFields) -> super::outcomes::CoordinationOutcome {
    super::outcomes::CoordinationOutcome::LeaderElected {
        group: fields.group,
        leader: fields.leader,
        fence: to_wire_fence(fields.fence),
        lease_expires_tick: fields.lease_expires_tick,
    }
}

pub(super) fn map_core_outcome(
    outcome: molten_coordination_core::replicated::ReplicatedControlOutcome,
) -> super::outcomes::CoordinationOutcome {
    match outcome {
        molten_coordination_core::replicated::ReplicatedControlOutcome::LockGranted {
            key,
            owner,
            fence,
            lease_expires_tick,
        } => lock_granted_outcome(LockGrantFields {
            key,
            owner,
            fence,
            lease_expires_tick,
        }),
        molten_coordination_core::replicated::ReplicatedControlOutcome::LockReleased { key, owner, fence } => {
            super::outcomes::CoordinationOutcome::LockReleased {
                key,
                owner,
                fence: to_wire_fence(fence),
            }
        }
        molten_coordination_core::replicated::ReplicatedControlOutcome::TickExpired(summary) => {
            super::outcomes::CoordinationOutcome::TickExpired {
                now_tick: summary.now_tick,
                total_expired: summary.total_expired(),
            }
        }
        molten_coordination_core::replicated::ReplicatedControlOutcome::SemaphoreConfigured { key, max_permits } => {
            super::outcomes::CoordinationOutcome::SemaphoreConfigured { key, max_permits }
        }
        molten_coordination_core::replicated::ReplicatedControlOutcome::SemaphoreGranted {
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
        molten_coordination_core::replicated::ReplicatedControlOutcome::SemaphoreReleased { key, holder, fence } => {
            super::outcomes::CoordinationOutcome::SemaphoreReleased {
                key,
                holder,
                fence: to_wire_fence(fence),
            }
        }
        molten_coordination_core::replicated::ReplicatedControlOutcome::CounterUpdated { key, value } => {
            super::outcomes::CoordinationOutcome::CounterUpdated { key, value }
        }
        molten_coordination_core::replicated::ReplicatedControlOutcome::LeaderElected {
            group,
            leader,
            fence,
            lease_expires_tick,
        } => leader_elected_outcome(LeaderElectionFields {
            group,
            leader,
            fence,
            lease_expires_tick,
        }),
        molten_coordination_core::replicated::ReplicatedControlOutcome::LeaderSteppedDown { group, leader, fence } => {
            super::outcomes::CoordinationOutcome::LeaderSteppedDown {
                group,
                leader,
                fence: to_wire_fence(fence),
            }
        }
    }
}

pub(super) fn map_core_error(
    err: molten_coordination_core::replicated::ReplicatedControlError,
) -> super::outcomes::CoordinationDenial {
    match err {
        molten_coordination_core::replicated::ReplicatedControlError::LockHeldByOther {
            key,
            holder,
            lease_expires_tick,
        } => super::outcomes::CoordinationDenial::LockHeld {
            key,
            holder,
            expires_tick: lease_expires_tick,
        },
        molten_coordination_core::replicated::ReplicatedControlError::StaleFenceToken {
            resource,
            expected,
            presented,
        } => super::outcomes::CoordinationDenial::StaleFenceToken {
            resource,
            presented: super::types::WireFenceToken::from(presented),
            highest_known: super::types::WireFenceToken::from(expected),
        },
        molten_coordination_core::replicated::ReplicatedControlError::OwnerMismatch { expected, presented } => {
            super::outcomes::CoordinationDenial::OwnerMismatch {
                resource: "coordination".to_owned(),
                expected,
                presented,
            }
        }
        other => super::outcomes::CoordinationDenial::Rejected(other.to_string()),
    }
}
