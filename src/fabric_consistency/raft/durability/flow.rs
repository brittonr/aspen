use preserves::ValueImpl;

use super::*;

/// Persist the snapshot, then, under retention authority, compact in crash-safe order: write
/// the compaction base after the synchronized snapshot, retire superseded snapshots, and
/// truncate only records the new snapshot covers. Recovery after any prefix of these steps
/// rebuilds the same state: the newest valid snapshot plus the hard state and entries above
/// its boundary.
// r[impl molten.consensus.durable_log_compaction]
pub(in super::super) fn persist_snapshot_through(
    port: &mut RedbReplicaPort,
    snapshot: &ReplicaSnapshot,
    is_suffix_retained: bool,
    retained: &ReplicaRetainedState<'_>,
    last_step: Option<CompactionStep>,
) -> crate::failures::Result<String> {
    if snapshot.snapshot_ref != snapshot_ref(snapshot)? {
        return Err(crate::failures::Failure::invalid_harness(
            "live Raft snapshot identity mismatch before persistence",
        ));
    }
    let value = snapshot_value(snapshot);
    let bytes = crate::codec::canonical_bytes(&value)?;
    let content_ref = crate::codec::content_ref_from_bytes(&bytes);
    port.append_value(
        crate::codec::record("raft-snapshot-suffix-v1", vec![
            crate::codec::string(&snapshot.snapshot_ref),
            crate::codec::bool_value(crate::codec::BooleanAtom::from(is_suffix_retained)),
        ]),
        crate::fabric_durability::DurabilityLevel::MachineLoss,
    )?;
    let generation = port.adapter.state().descriptor.generation;
    let covered_log_sequence = port.adapter.state().durable_log.last().map(|record| record.sequence);
    let request = crate::fabric_durability::SnapshotRequest {
        kind: crate::fabric_durability::SnapshotKind::Snapshot,
        generation,
        snapshot_ref: snapshot.snapshot_ref.clone(),
        content_ref,
        ordered_state_ref: snapshot.application_state_ref.clone(),
        covered_log_sequence,
        durability: crate::fabric_durability::DurabilityLevel::MachineLoss,
    };
    let snapshot_transition_ref = port.adapter.create_snapshot(&request, &bytes)?.transition_ref;
    let Some(authority_ref) = port.retention_authority_ref.clone() else {
        return Ok(snapshot_transition_ref);
    };
    if last_step < Some(CompactionStep::BaseStarted) {
        return Ok(snapshot_transition_ref);
    }
    debug_assert!(!authority_ref.is_empty());
    debug_assert!(!snapshot_transition_ref.is_empty());
    compact_after_snapshot(port, &CompactionContext {
        snapshot,
        retained,
        last_step,
        generation,
        authority_ref: &authority_ref,
        snapshot_transition_ref: &snapshot_transition_ref,
    })
}

struct CompactionContext<'a> {
    snapshot: &'a ReplicaSnapshot,
    retained: &'a ReplicaRetainedState<'a>,
    last_step: Option<CompactionStep>,
    generation: u64,
    authority_ref: &'a str,
    snapshot_transition_ref: &'a str,
}

fn compact_after_snapshot(port: &mut RedbReplicaPort, ctx: &CompactionContext<'_>) -> crate::failures::Result<String> {
    validate_retained_suffix(ctx.snapshot, ctx.retained)?;
    let base_sequence = port.adapter.state().next_log_sequence().map_err(|issue| {
        crate::failures::Failure::invalid_harness(format!("live Raft compaction base sequence denied: {issue:?}"))
    })?;
    // Only one entry is encoded at a time: neither an append nor its temporary canonical
    // value grows with the retained suffix. The footer is the completion boundary.
    let commit_index = retained_commit_index(&port.adapter.state().durable_log, ctx.snapshot.last_included_index)?;
    let base = super::super::recovery::compaction_base_value(ctx.snapshot, ctx.retained, commit_index);
    let mut base_ref = port.append_value(base, crate::fabric_durability::DurabilityLevel::MachineLoss)?;
    let base_value_ref = port
        .adapter
        .state()
        .durable_log
        .last()
        .ok_or_else(|| {
            crate::failures::Failure::invalid_harness("synchronized live Raft compaction base header missing")
        })?
        .value_ref
        .clone();
    if ctx.last_step == Some(CompactionStep::BaseStarted) {
        return Ok(base_ref);
    }
    for (offset, entry) in ctx.retained.entries.iter().enumerate() {
        port.append_value(
            crate::codec::record("raft-log-mutation-v1", vec![
                crate::codec::record("none", Vec::new()),
                crate::codec::sequence(vec![canonical::entry_value(entry)]),
            ]),
            crate::fabric_durability::DurabilityLevel::MachineLoss,
        )?;
        if ctx.last_step == Some(CompactionStep::BaseEntriesWritten(offset.saturating_add(1))) {
            return Ok(base_ref);
        }
    }
    base_ref = port.append_value(
        crate::codec::record("raft-compaction-end-v1", vec![crate::codec::string(&base_value_ref)]),
        crate::fabric_durability::DurabilityLevel::MachineLoss,
    )?;
    // r[impl molten.consensus.disk_loss_rebuild_entry]
    // Truncation removes every record before the base, an earlier rebuild marker included.
    if let Some(cause) = ctx.retained.rebuild {
        port.append_rebuild_marker(Some(cause))?;
    }
    if ctx.last_step <= Some(CompactionStep::BaseWritten) {
        return Ok(base_ref);
    }
    let retire_ref = port
        .adapter
        .retire_superseded_snapshots(ctx.generation, &ctx.snapshot.snapshot_ref, Some(ctx.authority_ref))?
        .transition_ref;
    if ctx.last_step <= Some(CompactionStep::SnapshotsRetired) {
        return Ok(retire_ref);
    }
    let truncate_ref = port
        .adapter
        .truncate_snapshot_covered(&molten_core::fabric_durability::CoveredTruncationInput {
            generation: ctx.generation,
            snapshot_ref: &ctx.snapshot.snapshot_ref,
            retain_from_sequence: base_sequence,
            authority_ref: Some(ctx.authority_ref),
        })?
        .transition_ref;
    debug_assert!(!base_ref.is_empty());
    debug_assert!(!truncate_ref.is_empty());
    crate::codec::canonical_hash(&crate::codec::record("raft-snapshot-compaction-v1", vec![
        crate::codec::string(ctx.snapshot_transition_ref),
        crate::codec::string(&base_ref),
        crate::codec::string(&retire_ref),
        crate::codec::string(&truncate_ref),
    ]))
}

/// The entries a compaction base keeps must continue the snapshot without a gap.
fn validate_retained_suffix(
    snapshot: &ReplicaSnapshot,
    retained: &ReplicaRetainedState<'_>,
) -> crate::failures::Result<()> {
    let is_contiguous = retained
        .entries
        .iter()
        .zip(snapshot.last_included_index.saturating_add(1)..)
        .all(|(entry, expected)| entry.index == expected && entry.term >= snapshot.last_included_term);
    if !is_contiguous || retained.term < snapshot.last_included_term {
        return Err(crate::failures::Failure::invalid_harness(
            "live Raft compaction base does not continue its snapshot",
        ));
    }
    Ok(())
}

/// Compaction also retains committed entries above an installed snapshot. Find their durable
/// boundary without constructing an encoded suffix or changing the executor's retained-state API.
fn retained_commit_index(
    records: &[crate::fabric_durability::LogRecord],
    snapshot_boundary: u64,
) -> crate::failures::Result<u64> {
    let mut committed = snapshot_boundary;
    for record in records {
        let decoded = crate::codec::strict_canonical_decode(&record.value)?;
        if let Some(fields) = decoded.value.collect_simple_record("raft-commit-boundary-v1", Some(1)) {
            committed = committed.max(canonical::required_u64(&fields[0], "compaction commit boundary")?);
        }
        if let Some(fields) = decoded.value.collect_simple_record("raft-compaction-start-v1", Some(6)) {
            committed = committed.max(canonical::required_u64(&fields[5], "compaction retained commit boundary")?);
        }
    }
    Ok(committed)
}
