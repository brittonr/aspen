use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// One snapshot a source holds.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SnapshotFact {
    pub last_included_index: u64,
    pub last_included_term: u64,
    pub content_ref: String,
}

/// One peer's snapshot report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerSnapshotReport {
    pub peer_id: String,
    pub snapshot: SnapshotFact,
    pub commit_index: u64,
}

/// The snapshot repair decision.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum SnapshotRepairDecision {
    KeepLocal,
    InstallFrom {
        peer_id: String,
        snapshot: SnapshotFact,
    },
    /// Two committed snapshots at one index name different content.
    ConflictingContent,
    Wait,
}

/// Choose a snapshot repair. A snapshot qualifies only at an index its peer
/// has committed, and every committed report at that index must name the same
/// content identity.
// r[impl molten.consensus.storage_fault_recovery]
pub fn decide_snapshot_repair(local: Option<&SnapshotFact>, peers: &[PeerSnapshotReport]) -> SnapshotRepairDecision {
    let committed = peers
        .iter()
        .take(MAX_RECOVERY_PEER_REPORTS)
        .filter(|report| report.commit_index >= report.snapshot.last_included_index)
        .collect::<Vec<_>>();
    let Some(best_index) = committed.iter().map(|report| report.snapshot.last_included_index).max() else {
        return if local.is_some() {
            SnapshotRepairDecision::KeepLocal
        } else {
            SnapshotRepairDecision::Wait
        };
    };
    let at_best = committed
        .iter()
        .filter(|report| report.snapshot.last_included_index == best_index)
        .collect::<Vec<_>>();
    if at_best.iter().map(|report| &report.snapshot).collect::<alloc::collections::BTreeSet<_>>().len() > 1 {
        return SnapshotRepairDecision::ConflictingContent;
    }
    debug_assert!(!at_best.is_empty());
    debug_assert!(at_best.iter().all(|report| report.snapshot.last_included_index == best_index));
    match (local, at_best.first()) {
        (Some(local), _) if local.last_included_index >= best_index => SnapshotRepairDecision::KeepLocal,
        (_, Some(report)) => SnapshotRepairDecision::InstallFrom {
            peer_id: report.peer_id.clone(),
            snapshot: report.snapshot.clone(),
        },
        (_, None) => SnapshotRepairDecision::Wait,
    }
}

/// One effect the shell executes for recovery. Networking, persistence, and
/// time stay in the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryEffect {
    /// Ask these admitted peers for their entries at these indices.
    QueryPeers {
        peers: Vec<String>,
        indices: Vec<u64>,
    },
    FetchEntry {
        from_peer: String,
        index: u64,
        entry: EntryIdentity,
    },
    /// Remove the local entry at this index and every later one.
    RemoveSuffixFrom {
        index: u64,
    },
    InstallSnapshot {
        from_peer: String,
        snapshot: SnapshotFact,
    },
}

/// Plan the effects of a set of index decisions, in index order. Waiting
/// indices are queried again; a conflict plans nothing.
// r[impl molten.consensus.storage_fault_recovery]
pub fn plan_recovery_effects(decisions: &[(u64, EntryRepairDecision)], peers: &[String]) -> Vec<RecoveryEffect> {
    let mut ordered = decisions.to_vec();
    ordered.sort_by_key(|(index, _)| *index);
    if ordered.iter().any(|(_, decision)| *decision == EntryRepairDecision::ConflictingHistory) {
        return Vec::new();
    }
    let mut effects = Vec::with_capacity(ordered.len().saturating_add(1));
    let waiting = ordered
        .iter()
        .filter(|(_, decision)| *decision == EntryRepairDecision::Wait)
        .map(|(index, _)| *index)
        .collect::<Vec<_>>();
    if !waiting.is_empty() {
        effects.push(RecoveryEffect::QueryPeers {
            peers: peers.to_vec(),
            indices: waiting,
        });
    }
    if let Some((index, _)) = ordered.iter().find(|(_, decision)| *decision == EntryRepairDecision::RemoveUncommitted) {
        effects.push(RecoveryEffect::RemoveSuffixFrom { index: *index });
    }
    for (index, decision) in &ordered {
        if let EntryRepairDecision::FetchCommitted { from_peer, entry }
        | EntryRepairDecision::ReplaceWithCommitted { from_peer, entry } = decision
        {
            effects.push(RecoveryEffect::FetchEntry {
                from_peer: from_peer.clone(),
                index: *index,
                entry: entry.clone(),
            });
        }
    }
    debug_assert!(ordered.windows(2).all(|pair| pair[0].0 <= pair[1].0));
    debug_assert!(ordered.iter().all(|(_, decision)| *decision != EntryRepairDecision::ConflictingHistory));
    effects
}
