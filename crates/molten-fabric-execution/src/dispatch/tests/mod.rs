//! Unit tests for [`super::ClusterActorRouter`].

mod failover;
mod mesh;
mod migration;
mod negative;

use super::*;

#[derive(Default)]
pub(super) struct AccumulatorHandler {
    pub(super) side_effects: Vec<String>,
    pub(super) inject_trap_on: Option<String>,
    pub(super) inject_budget_on: Option<String>,
    pub(super) corrupt_replay_on: Option<String>,
}

impl ClusterActorHandler for AccumulatorHandler {
    fn apply(&mut self, state: &[u8], command_id: &str, payload: &[u8]) -> Result<ActorStepResult, QuarantineReason> {
        if self.inject_trap_on.as_deref() == Some(command_id) {
            return Err(QuarantineReason::ActorTrap {
                detail: format!("wasm-unreachable:{command_id}"),
            });
        }
        if self.inject_budget_on.as_deref() == Some(command_id) {
            return Err(QuarantineReason::BudgetExceeded {
                budget_kind: "fuel".into(),
                observed: 100_001,
                max_allowed: 100_000,
            });
        }
        let current = if state.len() == 8 {
            let mut buf = [0u8; 8];
            buf.copy_from_slice(state);
            u64::from_le_bytes(buf)
        } else {
            0
        };
        let delta = if payload.len() == 8 {
            let mut buf = [0u8; 8];
            buf.copy_from_slice(payload);
            u64::from_le_bytes(buf)
        } else {
            1
        };
        let next = if self.corrupt_replay_on.as_deref() == Some(command_id) {
            current.saturating_add(delta).saturating_add(999)
        } else {
            current.saturating_add(delta)
        };
        self.side_effects.push(command_id.to_string());
        let new_state = next.to_le_bytes().to_vec();
        Ok(ActorStepResult {
            effect_request_ref: super::digest::blake3_ref(command_id.as_bytes()),
            effect_response_ref: super::digest::blake3_ref(&new_state),
            output_ref: super::digest::blake3_ref(&new_state),
            new_state,
        })
    }
}

pub(super) fn exec_req<'a>(
    actor_id: &'a str,
    node_id: &'a str,
    presented_epoch: u64,
    command_id: &'a str,
    payload: &'a [u8],
    now_tick: u64,
) -> ActorInvocationRequest<'a> {
    ActorInvocationRequest {
        actor_id,
        node_id,
        presented_epoch,
        command_id,
        payload,
        now_tick,
    }
}
