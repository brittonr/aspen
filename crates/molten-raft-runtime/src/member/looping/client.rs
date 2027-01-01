//! Client proposal and read-index handlers for [`super::RuntimeDriver`].

use crate::member::backend::RaftStorageBackend;
use crate::member::backend::RaftTransportBackend;

fn validate_propose_preconditions<S: RaftStorageBackend, T: RaftTransportBackend>(
    driver: &super::RuntimeDriver<S, T>,
    expected_fence: Option<(u64, u64)>,
) -> Result<(), crate::member::RuntimeError> {
    if let Some(err) = driver.halted_error() {
        return Err(err);
    }
    if driver.replica.role != molten_raft_core::model::ReplicaRole::Leader {
        return Err(crate::member::RuntimeError::NotLeader {
            node_id: driver.replica.node_id.clone(),
            term: driver.replica.current_term,
            leader_hint: driver.replica.leader_id.clone(),
        });
    }
    if !driver.seeded
        || driver.needs_genesis_snapshot
        || driver.replica.quorum_confirmed_term != Some(driver.replica.current_term)
    {
        return Err(crate::member::RuntimeError::LeaderNotReady {
            term: driver.replica.current_term,
        });
    }
    let Some(active_fence) = driver.term_fence.as_ref().filter(|f| f.term == driver.replica.current_term) else {
        return Err(crate::member::RuntimeError::LeaderNotReady {
            term: driver.replica.current_term,
        });
    };
    if molten_raft_core::transition::is_cut_off_leader(&driver.replica) {
        return Err(crate::member::RuntimeError::QuorumUnavailable {
            term: driver.replica.current_term,
        });
    }
    if let Some((exp_term, exp_token)) = expected_fence {
        if exp_token < active_fence.token || exp_term < active_fence.term {
            return Err(crate::member::RuntimeError::StaleFence {
                presented: exp_token,
                current: active_fence.token,
            });
        }
        if exp_token > active_fence.token || exp_term > active_fence.term {
            return Err(crate::member::RuntimeError::UnknownFence {
                presented: exp_token,
                current: active_fence.token,
            });
        }
    }
    Ok(())
}

pub(in crate::member) fn on_propose<S: RaftStorageBackend, T: RaftTransportBackend>(
    driver: &mut super::RuntimeDriver<S, T>,
    expected_fence: Option<(u64, u64)>,
    request_ref: String,
    payload: Vec<u8>,
    reply: tokio::sync::oneshot::Sender<Result<crate::member::CommitOutcome, crate::member::RuntimeError>>,
) {
    if let Err(err) = validate_propose_preconditions(driver, expected_fence) {
        driver.send_reply(reply, Err(err));
        return;
    }
    let next_index = driver
        .replica
        .log
        .last()
        .map(|e| e.index)
        .or_else(|| driver.replica.snapshot.as_ref().map(|s| s.last_included_index))
        .unwrap_or(0)
        .saturating_add(1);
    let command_ref = crate::naming::content_ref_bytes(&payload);
    driver.payloads.insert(command_ref.clone(), payload);
    driver.pending_proposals.insert(request_ref.clone(), crate::member::backend::PendingProposal {
        term: driver.replica.current_term,
        log_index: next_index,
        reply,
    });
    driver.step(molten_raft_core::model::ReplicaEvent::Propose {
        request_ref,
        command_ref,
        command_schema_ref: driver.command_schema_ref.clone(),
    });
}

pub(in crate::member) fn on_read_index<S: RaftStorageBackend, T: RaftTransportBackend>(
    driver: &mut super::RuntimeDriver<S, T>,
    request_ref: String,
    mode: molten_raft_core::model::ReadMode,
    reply: tokio::sync::oneshot::Sender<Result<crate::member::ReadBarrierOutcome, crate::member::RuntimeError>>,
) {
    if let Some(err) = driver.halted_error() {
        driver.send_reply(reply, Err(err));
        return;
    }
    if mode == molten_raft_core::model::ReadMode::Lease {
        driver.send_reply(
            reply,
            Err(crate::member::RuntimeError::UnsupportedReadMode {
                mode,
                reason: "ReadMode::Lease is denied fail-closed without admitted clock/timing assumptions".to_owned(),
            }),
        );
        return;
    }
    if mode == molten_raft_core::model::ReadMode::Linearizable {
        if driver.replica.role != molten_raft_core::model::ReplicaRole::Leader {
            let err = crate::member::RuntimeError::NotLeader {
                node_id: driver.replica.node_id.clone(),
                term: driver.replica.current_term,
                leader_hint: driver.replica.leader_id.clone(),
            };
            driver.send_reply(reply, Err(err));
            return;
        }
        if !driver.seeded
            || driver.needs_genesis_snapshot
            || driver.replica.quorum_confirmed_term != Some(driver.replica.current_term)
        {
            let err = crate::member::RuntimeError::LeaderNotReady {
                term: driver.replica.current_term,
            };
            driver.send_reply(reply, Err(err));
            return;
        }
        if molten_raft_core::transition::is_cut_off_leader(&driver.replica) {
            let err = crate::member::RuntimeError::QuorumUnavailable {
                term: driver.replica.current_term,
            };
            driver.send_reply(reply, Err(err));
            return;
        }
    }
    driver.pending_reads.insert(request_ref.clone(), crate::member::backend::PendingRead {
        term: driver.replica.current_term,
        reply,
    });
    driver.step(molten_raft_core::model::ReplicaEvent::Read { request_ref, mode });
}
