//! Conversions between wire coordination commands/outcomes and
//! `molten-coordination-core::replicated` domain types.
// r[impl molten.coordination.replicated_raft_backend]

use molten_coordination_core::replicated::RaftFenceToken;
use molten_coordination_core::replicated::ReplicatedCoordinationCommand;
use molten_coordination_core::replicated::ReplicatedCoordinationError;
use molten_coordination_core::replicated::ReplicatedCoordinationOutcome;

use super::outcomes::CoordinationDenial;
use super::outcomes::CoordinationOutcome;
use super::types::CoordinationCommand;
use super::types::WireFenceToken;

pub(super) fn map_to_core_command(cmd: CoordinationCommand) -> ReplicatedCoordinationCommand {
    match cmd {
        CoordinationCommand::AcquireLock {
            key,
            owner,
            lease_ticks,
            now_tick,
        } => ReplicatedCoordinationCommand::AcquireLock {
            key,
            owner,
            lease_ticks,
            now_tick,
        },
        CoordinationCommand::RenewLock {
            key,
            owner,
            fence,
            lease_ticks,
            now_tick,
        } => ReplicatedCoordinationCommand::RenewLock {
            key,
            owner,
            fence: RaftFenceToken::from(fence),
            lease_ticks,
            now_tick,
        },
        CoordinationCommand::ReleaseLock { key, owner, fence } => ReplicatedCoordinationCommand::ReleaseLock {
            key,
            owner,
            fence: RaftFenceToken::from(fence),
        },
        CoordinationCommand::CreateSemaphore { key, capacity } => {
            ReplicatedCoordinationCommand::CreateSemaphore { key, capacity }
        }
        CoordinationCommand::AcquireSemaphore {
            key,
            holder,
            permits,
            lease_ticks,
            now_tick,
        } => ReplicatedCoordinationCommand::AcquireSemaphore {
            key,
            holder,
            permits,
            lease_ticks,
            now_tick,
        },
        CoordinationCommand::ReleaseSemaphore { key, holder, fence } => {
            ReplicatedCoordinationCommand::ReleaseSemaphore {
                key,
                holder,
                fence: RaftFenceToken::from(fence),
            }
        }
        CoordinationCommand::CounterAdd {
            key,
            delta,
            fence_resource,
        } => ReplicatedCoordinationCommand::CounterAdd {
            key,
            delta,
            fence_resource: fence_resource.map(|(res, tok)| (res, RaftFenceToken::from(tok))),
        },
        CoordinationCommand::CounterCompareAndSwap { key, expected, next } => {
            ReplicatedCoordinationCommand::CounterCompareAndSwap { key, expected, next }
        }
        CoordinationCommand::CampaignLeader {
            group,
            candidate,
            lease_ticks,
            now_tick,
        } => ReplicatedCoordinationCommand::CampaignLeader {
            group,
            candidate,
            lease_ticks,
            now_tick,
        },
        CoordinationCommand::RenewLeader {
            group,
            leader,
            fence,
            lease_ticks,
            now_tick,
        } => ReplicatedCoordinationCommand::RenewLeader {
            group,
            leader,
            fence: RaftFenceToken::from(fence),
            lease_ticks,
            now_tick,
        },
        CoordinationCommand::StepDownLeader { group, leader, fence } => ReplicatedCoordinationCommand::StepDownLeader {
            group,
            leader,
            fence: RaftFenceToken::from(fence),
        },
        CoordinationCommand::ExpireTick { now_tick } => ReplicatedCoordinationCommand::ExpireTick { now_tick },
        _ => ReplicatedCoordinationCommand::ExpireTick { now_tick: 0 },
    }
}

pub(super) fn map_core_outcome(outcome: ReplicatedCoordinationOutcome) -> CoordinationOutcome {
    match outcome {
        ReplicatedCoordinationOutcome::LockGranted {
            key,
            owner,
            fence,
            lease_expires_tick,
        } => CoordinationOutcome::LockGranted {
            key,
            owner,
            fence: WireFenceToken::from(fence),
            lease_expires_tick,
        },
        ReplicatedCoordinationOutcome::LockReleased { key, owner, fence } => CoordinationOutcome::LockReleased {
            key,
            owner,
            fence: WireFenceToken::from(fence),
        },
        ReplicatedCoordinationOutcome::TickExpired(summary) => CoordinationOutcome::TickExpired {
            now_tick: summary.now_tick,
            total_expired: summary.total_expired(),
        },
        ReplicatedCoordinationOutcome::SemaphoreConfigured { key, capacity } => {
            CoordinationOutcome::SemaphoreConfigured { key, capacity }
        }
        ReplicatedCoordinationOutcome::SemaphoreGranted {
            key,
            holder,
            permits,
            fence,
            lease_expires_tick,
        } => CoordinationOutcome::SemaphoreGranted {
            key,
            holder,
            permits,
            fence: WireFenceToken::from(fence),
            lease_expires_tick,
        },
        ReplicatedCoordinationOutcome::SemaphoreReleased { key, holder, fence } => {
            CoordinationOutcome::SemaphoreReleased {
                key,
                holder,
                fence: WireFenceToken::from(fence),
            }
        }
        ReplicatedCoordinationOutcome::CounterUpdated { key, value } => {
            CoordinationOutcome::CounterUpdated { key, value }
        }
        ReplicatedCoordinationOutcome::LeaderElected {
            group,
            leader,
            fence,
            lease_expires_tick,
        } => CoordinationOutcome::LeaderElected {
            group,
            leader,
            fence: WireFenceToken::from(fence),
            lease_expires_tick,
        },
        ReplicatedCoordinationOutcome::LeaderSteppedDown { group, leader, fence } => {
            CoordinationOutcome::LeaderSteppedDown {
                group,
                leader,
                fence: WireFenceToken::from(fence),
            }
        }
    }
}

pub(super) fn map_core_error(err: ReplicatedCoordinationError) -> CoordinationDenial {
    match err {
        ReplicatedCoordinationError::LockHeldByOther {
            key,
            holder,
            lease_expires_tick,
        } => CoordinationDenial::LockHeld {
            key,
            holder,
            expires_tick: lease_expires_tick,
        },
        ReplicatedCoordinationError::StaleFenceToken {
            resource,
            expected,
            presented,
        } => CoordinationDenial::StaleFenceToken {
            resource,
            presented: WireFenceToken::from(presented),
            highest_known: WireFenceToken::from(expected),
        },
        ReplicatedCoordinationError::OwnerMismatch { expected, presented } => CoordinationDenial::OwnerMismatch {
            resource: "coordination".to_owned(),
            expected,
            presented,
        },
        other => CoordinationDenial::Rejected(other.to_string()),
    }
}
