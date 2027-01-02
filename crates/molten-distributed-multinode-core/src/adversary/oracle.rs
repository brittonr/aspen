//! Shared safety-invariant oracle checks and canonical trace hashing helpers.

pub(super) fn verify_ownership_monotonicity(
    ownership_log: &[super::journal::ActiveOwnershipObservation],
) -> Result<(), super::fault::InvariantViolation> {
    let mut by_tick: Vec<(u64, usize, &super::journal::ActiveOwnershipObservation)> =
        ownership_log.iter().enumerate().map(|(idx, obs)| (obs.tick, idx, obs)).collect();
    by_tick.sort_by_key(|&(tick, idx, _)| (tick, idx));
    for pair in by_tick.windows(2) {
        let first = pair[0].2;
        let second = pair[1].2;
        if first.tick == second.tick && (first.owner != second.owner || first.epoch != second.epoch) {
            return Err(super::fault::InvariantViolation::SplitBrain {
                actor_id: second.actor_id.clone(),
                tick: second.tick,
                first_owner: first.owner.clone(),
                first_epoch: first.epoch,
                second_owner: second.owner.clone(),
                second_epoch: second.epoch,
            });
        }
    }

    let mut by_epoch: Vec<(u64, usize, &super::journal::ActiveOwnershipObservation)> =
        ownership_log.iter().enumerate().map(|(idx, obs)| (obs.epoch, idx, obs)).collect();
    by_epoch.sort_by_key(|&(epoch, idx, _)| (epoch, idx));
    for pair in by_epoch.windows(2) {
        let first = pair[0].2;
        let second = pair[1].2;
        if first.epoch == second.epoch && first.owner != second.owner {
            return Err(super::fault::InvariantViolation::SplitBrain {
                actor_id: second.actor_id.clone(),
                tick: second.tick,
                first_owner: first.owner.clone(),
                first_epoch: second.epoch,
                second_owner: second.owner.clone(),
                second_epoch: second.epoch,
            });
        }
    }

    let mut max_epoch = 0u64;
    for obs in ownership_log {
        if obs.epoch < max_epoch {
            return Err(super::fault::InvariantViolation::NonMonotonicEpoch {
                actor_id: obs.actor_id.clone(),
                previous_epoch: max_epoch,
                observed_epoch: obs.epoch,
            });
        }
        max_epoch = obs.epoch;
    }
    debug_assert_eq!(by_tick.len(), ownership_log.len());
    debug_assert_eq!(by_epoch.len(), ownership_log.len());
    Ok(())
}

pub(super) fn verify_peer_linearizability(
    actor_id: &str,
    acked_writes: &[super::journal::AckedWrite],
    nodes: &[super::journal::SimNode],
) -> Result<(), super::fault::InvariantViolation> {
    let mut expected_state = 0i64;
    for ack in acked_writes {
        expected_state = expected_state.wrapping_add(ack.delta);
        if expected_state != ack.expected_after_value {
            return Err(super::fault::InvariantViolation::LinearizabilityViolation {
                actor_id: actor_id.to_string(),
                detail: format!(
                    "seq {} ack mismatch: computed {} != acked {}",
                    ack.seq, expected_state, ack.expected_after_value
                ),
            });
        }
    }
    for node in nodes.iter().filter(|n| n.alive) {
        let actual_state = node.durable.current_value(actor_id);
        if actual_state != expected_state {
            return Err(super::fault::InvariantViolation::LinearizabilityViolation {
                actor_id: actor_id.to_string(),
                detail: format!(
                    "peer '{}' final state {actual_state} != linearizable expected {expected_state}",
                    node.name
                ),
            });
        }
        for ack in acked_writes {
            if !node.durable.applied_commands.contains(&ack.command_id) {
                return Err(super::fault::InvariantViolation::LinearizabilityViolation {
                    actor_id: actor_id.to_string(),
                    detail: format!("peer '{}' lost committed write '{}'", node.name, ack.command_id),
                });
            }
        }
    }
    debug_assert!(nodes.iter().filter(|n| n.alive).all(|n| n.durable.current_value(actor_id) == expected_state));
    debug_assert!(acked_writes.last().is_none_or(|ack| ack.expected_after_value == expected_state));
    Ok(())
}

pub(super) fn verify_unique_side_effects(
    actor_id: &str,
    side_effect_ledger: &[(String, String)],
) -> Result<(), super::fault::InvariantViolation> {
    let mut ordered: Vec<(&str, usize, &str)> = side_effect_ledger
        .iter()
        .enumerate()
        .map(|(idx, (cmd, node))| (cmd.as_str(), idx, node.as_str()))
        .collect();
    ordered.sort_by_key(|&(cmd, idx, _)| (cmd, idx));
    for pair in ordered.windows(2) {
        if pair[0].0 == pair[1].0 {
            return Err(super::fault::InvariantViolation::DuplicateSideEffectDetected {
                actor_id: actor_id.to_string(),
                command_id: pair[1].0.to_string(),
                first_node: pair[0].2.to_string(),
                second_node: pair[1].2.to_string(),
            });
        }
    }
    Ok(())
}

pub(super) fn hash_trace_with_prefix(prefix: &[u8], trace: &[super::types::ChaosTraceEvent]) -> String {
    let mut buf = Vec::with_capacity(prefix.len().saturating_add(trace.len().saturating_mul(64)));
    buf.extend_from_slice(prefix);
    for ev in trace {
        buf.extend_from_slice(&ev.tick.to_le_bytes());
        buf.extend_from_slice(ev.kind.as_bytes());
        buf.push(0);
        buf.extend_from_slice(ev.node.as_bytes());
        buf.push(0);
        buf.extend_from_slice(ev.actor_id.as_bytes());
        buf.push(0);
        buf.extend_from_slice(&ev.epoch.to_le_bytes());
        buf.extend_from_slice(&ev.seq.to_le_bytes());
        buf.extend_from_slice(&ev.state_value.to_le_bytes());
    }
    molten_preserves_shell::content_ref_from_bytes(&buf)
}

pub(super) struct TraceEventInput<'a> {
    pub(super) tick: u64,
    pub(super) kind: &'static str,
    pub(super) node: &'a str,
    pub(super) actor_id: &'static str,
    pub(super) epoch: u64,
    pub(super) seq: u64,
    pub(super) state_value: i64,
}

pub(super) fn build_trace_event(input: TraceEventInput<'_>) -> super::types::ChaosTraceEvent {
    super::types::ChaosTraceEvent {
        tick: input.tick,
        kind: input.kind,
        node: input.node.to_string(),
        actor_id: input.actor_id.to_string(),
        epoch: input.epoch,
        seq: input.seq,
        state_value: input.state_value,
    }
}
