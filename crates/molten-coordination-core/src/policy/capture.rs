//! The canonical coordination state snapshot and the retention pins of active state.

use molten_preserves_core::bounded::PushLimited;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlStateSnapshot {
    pub state_ref: String,
    pub retention_refs: Vec<String>,
    pub value: molten_preserves_core::model::PackedValue,
}

/// v2 adds the committed coordination time `(time_basis_ref, ticks)` and each lock/election lease
/// expiry, so lease expiry is replayable from the snapshot alone.
pub fn control_state_snapshot_value(
    state: &crate::committed::ControlState,
) -> crate::denial::Result<molten_preserves_core::model::PackedValue> {
    molten_preserves_core::bounded::ensure_count_at_most(
        state.locks.len(),
        crate::vocab::MAX_COORDINATION_ITEMS,
        "coordination locks",
    )?;
    molten_preserves_core::bounded::ensure_count_at_most(
        state.queues.len(),
        crate::vocab::MAX_COORDINATION_ITEMS,
        "coordination queues",
    )?;
    molten_preserves_core::bounded::ensure_count_at_most(
        state.semaphores.len(),
        crate::vocab::MAX_COORDINATION_ITEMS,
        "coordination semaphores",
    )?;
    molten_preserves_core::bounded::ensure_count_at_most(
        state.registry.len(),
        crate::vocab::MAX_COORDINATION_ITEMS,
        "coordination registry",
    )?;
    let retention_refs = retention_refs_for_state(state)?;
    debug_assert!(state.next_fencing_token > 0);
    debug_assert!(retention_refs.len() >= state.locks.len());
    Ok(molten_preserves_core::build::record("coordination-state-snapshot-v2", vec![
        molten_preserves_core::build::string(molten_preserves_core::schema::COORDINATION_STATE_SNAPSHOT_SCHEMA),
        molten_preserves_core::build::record("locks", vec![molten_preserves_core::build::sequence(lock_records(
            &state.locks,
        ))]),
        molten_preserves_core::build::record("queues", vec![molten_preserves_core::build::sequence(queue_records(
            &state.queues,
        ))]),
        molten_preserves_core::build::record("semaphores", vec![molten_preserves_core::build::sequence(
            semaphore_records(&state.semaphores),
        )]),
        molten_preserves_core::build::record("rates", vec![molten_preserves_core::build::sequence(rate_records(
            &state.rates,
        ))]),
        molten_preserves_core::build::record("elections", vec![molten_preserves_core::build::sequence(
            election_records(&state.elections),
        )]),
        molten_preserves_core::build::record("barriers", vec![molten_preserves_core::build::sequence(
            barrier_records(&state.barriers),
        )]),
        molten_preserves_core::build::record("registry", vec![molten_preserves_core::build::sequence(
            registry_records(&state.registry),
        )]),
        molten_preserves_core::build::record("next-fencing-token", vec![molten_preserves_core::build::u64_value(
            state.next_fencing_token,
        )]),
        molten_preserves_core::build::record("time", vec![
            molten_preserves_core::build::string(&state.time_basis_ref),
            molten_preserves_core::build::u64_value(state.time_ticks),
        ]),
        molten_preserves_core::build::record("retention", vec![crate::values::strings_sequence(&retention_refs)]),
        crate::values::checks_value(&[
            ("deterministic-state-order", "pass"),
            ("active-state-retention-pins", "pass"),
            ("control-plane-reflection-source", "pass"),
        ]),
    ]))
}

pub fn parse_control_state_snapshot(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::denial::Result<ControlStateSnapshot> {
    let fields = crate::values::simple_record(value, "coordination-state-snapshot-v2", 12)?;
    crate::values::require_schema(
        &fields[0],
        molten_preserves_core::schema::COORDINATION_STATE_SNAPSHOT_SCHEMA,
        crate::refcheck::FieldLabel("coordination state schema"),
    )?;
    let retention_refs = crate::values::record_ref_sequence(&fields[10], "retention")?;
    crate::values::require_check(
        &crate::values::parse_checks(&fields[11])?,
        "deterministic-state-order",
        crate::refcheck::FieldLabel("coordination state"),
    )?;
    Ok(ControlStateSnapshot {
        state_ref: crate::values::canonical_hash(value),
        retention_refs,
        value: value.clone(),
    })
}

/// The canonical snapshot of `state`.
pub fn snapshot_from_state(state: &crate::committed::ControlState) -> crate::denial::Result<ControlStateSnapshot> {
    parse_control_state_snapshot(&control_state_snapshot_value(state)?)
}

/// Token refs of held locks and leaders, then the endpoint and evidence refs of registry entries.
pub fn retention_refs_for_state(state: &crate::committed::ControlState) -> crate::denial::Result<Vec<String>> {
    let label = "coordination retention refs";
    let mut refs = Vec::new();
    for lock in state.locks.values() {
        refs.push_limited(lock.token_ref.clone(), crate::vocab::MAX_COORDINATION_REFS, label)?;
    }
    for election in state.elections.values() {
        refs.push_limited(election.token_ref.clone(), crate::vocab::MAX_COORDINATION_REFS, label)?;
    }
    for entry in state.registry.values() {
        refs.push_limited(entry.endpoint_ref.clone(), crate::vocab::MAX_COORDINATION_REFS, label)?;
        refs.push_limited(entry.evidence_ref.clone(), crate::vocab::MAX_COORDINATION_REFS, label)?;
    }
    Ok(refs)
}

fn lock_records(
    locks: &alloc::collections::BTreeMap<String, crate::committed::LockState>,
) -> Vec<molten_preserves_core::model::PackedValue> {
    let lock_record = |(key, lock): (&String, &crate::committed::LockState)| {
        molten_preserves_core::build::record("lock", vec![
            molten_preserves_core::build::string(key),
            molten_preserves_core::build::string(&lock.owner),
            molten_preserves_core::build::u64_value(lock.token),
            molten_preserves_core::build::string(&lock.token_ref),
            molten_preserves_core::build::u64_value(lock.lease_epoch),
            molten_preserves_core::build::u64_value(lock.lease_expires_at),
        ])
    };
    locks.iter().map(lock_record).collect()
}

fn queue_records(
    queues: &alloc::collections::BTreeMap<String, Vec<String>>,
) -> Vec<molten_preserves_core::model::PackedValue> {
    queues
        .iter()
        .map(|(key, items)| {
            molten_preserves_core::build::record("queue", vec![
                molten_preserves_core::build::string(key),
                crate::values::strings_sequence(items),
            ])
        })
        .collect()
}

fn semaphore_records(
    semaphores: &alloc::collections::BTreeMap<String, alloc::collections::BTreeSet<String>>,
) -> Vec<molten_preserves_core::model::PackedValue> {
    let semaphore_record = |(key, holders): (&String, &alloc::collections::BTreeSet<String>)| {
        let values = holders.iter().cloned().collect::<Vec<_>>();
        molten_preserves_core::build::record("semaphore", vec![
            molten_preserves_core::build::string(key),
            crate::values::strings_sequence(&values),
        ])
    };
    semaphores.iter().map(semaphore_record).collect()
}

fn rate_records(rates: &alloc::collections::BTreeMap<String, u64>) -> Vec<molten_preserves_core::model::PackedValue> {
    rates
        .iter()
        .map(|(key, used)| {
            molten_preserves_core::build::record("rate", vec![
                molten_preserves_core::build::string(key),
                molten_preserves_core::build::u64_value(*used),
            ])
        })
        .collect()
}

fn election_records(
    elections: &alloc::collections::BTreeMap<String, crate::committed::ElectionState>,
) -> Vec<molten_preserves_core::model::PackedValue> {
    let election_record = |(key, election): (&String, &crate::committed::ElectionState)| {
        molten_preserves_core::build::record("election", vec![
            molten_preserves_core::build::string(key),
            molten_preserves_core::build::string(&election.leader),
            molten_preserves_core::build::u64_value(election.token),
            molten_preserves_core::build::string(&election.token_ref),
            molten_preserves_core::build::u64_value(election.lease_expires_at),
        ])
    };
    elections.iter().map(election_record).collect()
}

fn barrier_records(
    barriers: &alloc::collections::BTreeMap<String, crate::committed::BarrierState>,
) -> Vec<molten_preserves_core::model::PackedValue> {
    let barrier_record = |(key, barrier): (&String, &crate::committed::BarrierState)| {
        let participants = barrier.participants.iter().cloned().collect::<Vec<_>>();
        molten_preserves_core::build::record("barrier", vec![
            molten_preserves_core::build::string(key),
            crate::values::strings_sequence(&participants),
            molten_preserves_core::build::u64_value(barrier.required),
            molten_preserves_core::build::string(barrier_status(if barrier.is_released {
                BarrierReleaseState::Released
            } else {
                BarrierReleaseState::Waiting
            })),
        ])
    };
    barriers.iter().map(barrier_record).collect()
}

fn registry_records(
    registry: &alloc::collections::BTreeMap<String, crate::committed::RegistryEntry>,
) -> Vec<molten_preserves_core::model::PackedValue> {
    let entry_record = |(key, entry): (&String, &crate::committed::RegistryEntry)| {
        molten_preserves_core::build::record("registry-entry", vec![
            molten_preserves_core::build::string(key),
            molten_preserves_core::build::string(&entry.endpoint_ref),
            molten_preserves_core::build::string(&entry.evidence_ref),
        ])
    };
    registry.iter().map(entry_record).collect()
}

/// Whether a coordination barrier has reached its required party count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum BarrierReleaseState {
    Waiting,
    Released,
}

/// `released` once a barrier has its required parties, `waiting` before.
pub fn barrier_status(state: BarrierReleaseState) -> &'static str {
    match state {
        BarrierReleaseState::Released => "released",
        BarrierReleaseState::Waiting => "waiting",
    }
}
