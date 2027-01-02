//! Bounded queues, semaphores, and the lifetime acquisition quota (`rate-limit`).

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
const VECTOR_OVERFLOW: &str = "coordination vector length overflow";
const SET_OVERFLOW: &str = "coordination set length overflow";

pub(super) fn prepare_queue_enqueue(
    committed: super::Committed<'_>,
    request: &crate::petition::ControlRequest,
) -> crate::denial::Result<super::PreparedMutation> {
    let item = super::body::payload_text(request, "item")?;
    let mut state = committed.state.clone();
    let current_len = match state.queues.get(&request.key) {
        Some(values) => super::len_u64(values.len(), VECTOR_OVERFLOW)?,
        None => 0,
    };
    if current_len >= committed.manifest.max_queue_items {
        return Err(crate::denial::ControlError::Denied("coordination queue overflow"));
    }
    let queue = state.queues.entry(request.key.clone()).or_default();
    molten_preserves_core::bounded::ensure_count_at_most(
        queue.len().saturating_add(1),
        crate::vocab::MAX_COORDINATION_ITEMS,
        "coordination queue items",
    )?;
    queue.push(item.clone());
    debug_assert!(current_len < committed.manifest.max_queue_items);
    debug_assert!(!queue.is_empty());
    let fact = molten_preserves_core::build::record("queue-depth", vec![
        molten_preserves_core::build::string(&request.key),
        molten_preserves_core::build::u64_value(current_len.saturating_add(1)),
        molten_preserves_core::build::string(&item),
    ]);
    Ok(super::PreparedMutation::untokened(state, fact, &[
        ("fifo-queue", "pass"),
        ("capacity-checked", "pass"),
    ]))
}

pub(super) fn prepare_queue_dequeue(
    committed: super::Committed<'_>,
    request: &crate::petition::ControlRequest,
) -> crate::denial::Result<super::PreparedMutation> {
    let queue = committed
        .state
        .queues
        .get(&request.key)
        .ok_or(crate::denial::ControlError::Denied("coordination queue empty"))?;
    let item = queue.first().cloned().ok_or(crate::denial::ControlError::Denied("coordination queue empty"))?;
    let mut state = committed.state.clone();
    let remaining = state
        .queues
        .get_mut(&request.key)
        .ok_or(crate::denial::ControlError::Denied("coordination queue missing during dequeue"))?;
    remaining.remove(0);
    let depth = super::len_u64(remaining.len(), VECTOR_OVERFLOW)?;
    debug_assert_eq!(remaining.len().saturating_add(1), queue.len());
    debug_assert!(!item.is_empty());
    let fact = molten_preserves_core::build::record("queue-depth", vec![
        molten_preserves_core::build::string(&request.key),
        molten_preserves_core::build::u64_value(depth),
        molten_preserves_core::build::string(&item),
    ]);
    Ok(super::PreparedMutation::untokened(state, fact, &[
        ("fifo-queue", "pass"),
        ("dequeue-committed", "pass"),
    ]))
}

pub(super) fn prepare_semaphore_acquire(
    committed: super::Committed<'_>,
    request: &crate::petition::ControlRequest,
) -> crate::denial::Result<super::PreparedMutation> {
    let max_holders = committed.manifest.max_semaphore_holders;
    let mut state = committed.state.clone();
    let holders = state.semaphores.entry(request.key.clone()).or_default();
    if holders.contains(&request.client_session) {
        return Err(crate::denial::ControlError::Denied("coordination semaphore already held by client"));
    }
    if super::len_u64(holders.len(), SET_OVERFLOW)? >= max_holders {
        return Err(crate::denial::ControlError::Denied("coordination semaphore exhausted"));
    }
    molten_preserves_core::bounded::ensure_count_at_most(
        holders.len().saturating_add(1),
        crate::vocab::MAX_COORDINATION_ITEMS,
        "coordination semaphore holders",
    )?;
    holders.insert(request.client_session.clone());
    let available = max_holders.saturating_sub(super::len_u64(holders.len(), SET_OVERFLOW)?);
    debug_assert!(holders.contains(&request.client_session));
    debug_assert!(available < max_holders);
    let fact = molten_preserves_core::build::record("semaphore-available", vec![
        molten_preserves_core::build::string(&request.key),
        molten_preserves_core::build::u64_value(available),
    ]);
    Ok(super::PreparedMutation::untokened(state, fact, &[
        ("semaphore-bounds", "pass"),
        ("capacity-checked", "pass"),
    ]))
}

pub(super) fn prepare_semaphore_release(
    committed: super::Committed<'_>,
    request: &crate::petition::ControlRequest,
) -> crate::denial::Result<super::PreparedMutation> {
    let mut state = committed.state.clone();
    let holders = state
        .semaphores
        .get_mut(&request.key)
        .ok_or(crate::denial::ControlError::Denied("coordination semaphore not held"))?;
    if !holders.remove(&request.client_session) {
        return Err(crate::denial::ControlError::Denied("coordination semaphore release holder mismatch"));
    }
    let available = committed
        .manifest
        .max_semaphore_holders
        .saturating_sub(super::len_u64(holders.len(), SET_OVERFLOW)?);
    debug_assert!(!holders.contains(&request.client_session));
    debug_assert!(available <= committed.manifest.max_semaphore_holders);
    let fact = molten_preserves_core::build::record("semaphore-available", vec![
        molten_preserves_core::build::string(&request.key),
        molten_preserves_core::build::u64_value(available),
    ]);
    Ok(super::PreparedMutation::untokened(state, fact, &[
        ("semaphore-bounds", "pass"),
        ("release-committed", "pass"),
    ]))
}

/// The `rate-limit` service is a per-key acquisition quota for the lifetime of the coordination
/// state. The quota does not consult the coordination clock, so nothing resets the count; the wire
/// name stays `rate-limit` for manifest and receipt compatibility.
// r[impl molten.coordination.rate_limit_semaphore]
pub(super) fn prepare_rate_acquire(
    committed: super::Committed<'_>,
    request: &crate::petition::ControlRequest,
) -> crate::denial::Result<super::PreparedMutation> {
    let used = committed.state.rates.get(&request.key).copied().unwrap_or(0);
    if used >= committed.manifest.max_rate_acquisitions {
        return Err(crate::denial::ControlError::Denied("coordination rate-limit quota exhausted; it does not reset"));
    }
    let mut state = committed.state.clone();
    state.rates.insert(request.key.clone(), used.saturating_add(1));
    let fact = molten_preserves_core::build::record("rate-limit", vec![
        molten_preserves_core::build::string(&request.key),
        molten_preserves_core::build::u64_value(used.saturating_add(1)),
        molten_preserves_core::build::u64_value(committed.manifest.max_rate_acquisitions),
    ]);
    Ok(super::PreparedMutation::untokened(state, fact, &[("rate-limit-bounds", "pass")]))
}
