//! The durable rebuild marker of a member with no Raft state it can vouch for
//! (`raft-rebuild-marker-v1`), and the start over an empty Raft namespace that sets it.
//!
//! Every start over an empty namespace writes the set marker before anything else; the kernel's
//! `PersistRebuildMarker` effects set it on detection and clear it on admission; a compaction that
//! runs mid-rebuild writes it again after its base. Recovery replay takes the latest record, and a
//! set marker restarts the member in its rebuild's floor phase under a fresh round ref.

use preserves::ValueImpl;

use super::*;

const REBUILD_MARKER_RECORD: &str = "raft-rebuild-marker-v1";
const REBUILD_MARKER_ARITY: usize = 1;
/// Bytes of operating-system entropy behind each rebuild round ref.
const ROUND_NONCE_BYTES: usize = 32;

fn marker_value(rebuild: Option<RebuildCause>) -> preserves::IOValue {
    let cause = rebuild.map_or_else(
        || crate::codec::record("none", Vec::new()),
        |cause| crate::codec::record("some", vec![crate::codec::string(cause.as_str())]),
    );
    crate::codec::record(REBUILD_MARKER_RECORD, vec![cause])
}

/// The marker a durable record holds: `Some(Some(cause))` set, `Some(None)` cleared, `None` when
/// the record is not a rebuild marker.
fn parse_marker(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<Option<Option<RebuildCause>>> {
    let Some(fields) = value.collect_simple_record(REBUILD_MARKER_RECORD, Some(REBUILD_MARKER_ARITY)) else {
        return Ok(None);
    };
    if fields[0].collect_simple_record("none", Some(0)).is_some() {
        return Ok(Some(None));
    }
    let cause = fields[0]
        .collect_simple_record("some", Some(1))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("live Raft rebuild marker is malformed"))?;
    let name = canonical::required_string(&cause[0], "live Raft rebuild cause")?;
    RebuildCause::from_name(&name)
        .map(|cause| Some(Some(cause)))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("live Raft rebuild marker names an unknown cause"))
}

/// Replay one durable record into `state` if it is a rebuild marker; returns whether it was. A set
/// marker starts the floor phase under a placeholder round that `plan_recovery` renews; a cleared
/// one leaves an ordinary voter. Hard-state records replayed later keep a set marker's rebuild.
// r[impl molten.consensus.disk_loss_rebuild_entry]
pub(in crate::fabric_consistency::raft) fn replay_marker(
    state: &mut ReplicaState,
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<bool> {
    let Some(rebuild) = parse_marker(value)? else {
        return Ok(false);
    };
    state.rejoin = match rebuild {
        Some(cause) => ReplicaRejoin::Rebuilding(Rebuild::starting(cause, state.active_election_timer_ref.clone())),
        None => ReplicaRejoin::Voter,
    };
    Ok(true)
}

impl RedbReplicaPort {
    pub(super) fn append_rebuild_marker(&mut self, rebuild: Option<RebuildCause>) -> crate::failures::Result<String> {
        self.append_value(marker_value(rebuild), crate::fabric_durability::DurabilityLevel::MachineLoss)
    }

    /// Plan a live replica's start over this port's Raft namespace: recovery of the state it holds,
    /// or, over an empty namespace, the empty start. Every live start that persists Raft state
    /// plans through here, so no service starts an empty namespace as a voter.
    // r[impl molten.consensus.disk_loss_rebuild_entry]
    pub fn plan_start(&mut self, start_plan: ReplicaStartPlan) -> crate::failures::Result<PlannedStart> {
        let state = self.adapter.state();
        if !state.durable_log.is_empty() || !state.buffered_log.is_empty() || !state.snapshots.is_empty() {
            return Ok(PlannedStart::Recovered(Box::new(self.plan_recovery(start_plan)?)));
        }
        self.plan_empty_start(start_plan).map(|plan| PlannedStart::Empty(Box::new(plan)))
    }

    /// The start of a member whose Raft namespace holds no durable state. It cannot tell a fresh
    /// cohort's first start from a replaced disk, so it never starts as a voter: the set marker is
    /// made durable here, before any start effect (the executor's intent fence included), and the
    /// member starts its rebuild under a fresh round. A crash before the marker leaves the
    /// namespace empty; one after it resumes the rebuild.
    fn plan_empty_start(&mut self, mut start_plan: ReplicaStartPlan) -> crate::failures::Result<ReplicaStartPlan> {
        let cause = RebuildCause::EmptyStart;
        let rebuilding = begin_fresh_round(&start_plan.state, cause)?;
        self.append_rebuild_marker(Some(cause))?;
        start_plan.state = rebuilding;
        Ok(start_plan)
    }
}

/// Canonical refs identifying a replica's durable log and snapshot store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplicaStorageRefs {
    pub durable_log_ref: String,
    pub snapshot_store_ref: String,
}

/// How a live replica starts over its Raft namespace.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PlannedStart {
    /// The namespace was empty: the member starts its rebuild, its set marker already durable.
    Empty(Box<ReplicaStartPlan>),
    /// The namespace held state, recovered by [`RedbReplicaPort::plan_recovery`].
    Recovered(Box<ReplicaPlan>),
}

impl PlannedStart {
    /// The plan the replica starts from.
    pub fn into_start_plan(self) -> ReplicaStartPlan {
        match self {
            Self::Empty(plan) => *plan,
            Self::Recovered(recovery) => recovery.start_plan,
        }
    }

    /// Whether the start recovers committed history: a durable commit or a snapshot. An empty
    /// start has none, and neither has a namespace that holds only the rebuild marker (a crash
    /// right after an empty start planned it), hard state or uncommitted entries, so a store the
    /// service derives from committed entries may still start from its genesis.
    // r[impl molten.consensus.disk_loss_rebuild_entry]
    pub fn has_committed_history(&self) -> bool {
        match self {
            Self::Empty(_) => false,
            Self::Recovered(recovery) => {
                recovery.start_plan.state.commit_index != INITIAL_COMMIT_INDEX
                    || recovery.start_plan.state.snapshot.is_some()
            }
        }
    }
}

/// Give a recovered rebuild a round ref unique to this process start, so no report from an earlier
/// rebuild of this member is ever taken as a report made after its loss.
pub(super) fn renew_round(state: &mut ReplicaState) -> crate::failures::Result<()> {
    let ReplicaRejoin::Rebuilding(rebuild) = &state.rejoin else {
        return Ok(());
    };
    *state = begin_fresh_round(state, rebuild.cause)?;
    Ok(())
}

/// `state` in the floor phase of a rebuild for `cause`, under a round ref drawn from operating
/// system entropy.
fn begin_fresh_round(state: &ReplicaState, cause: RebuildCause) -> crate::failures::Result<ReplicaState> {
    let mut nonce = [0_u8; ROUND_NONCE_BYTES];
    crate::fabric_time::CryptographicEntropySource::fill_secret(
        &mut crate::fabric_time::OperatingSystemEntropySource,
        &mut nonce,
    )?;
    let round_ref = crate::codec::canonical_hash(&crate::codec::record("raft-rebuild-round-v1", vec![
        crate::codec::string(&state.node_id),
        crate::codec::string(&state.profile.group_binding_ref),
        preserves::IOValue::bytes(nonce),
    ]))?;
    molten_raft_core::transition::begin_rebuild(state, cause, round_ref, &CanonicalReplicaIdentity)
        .map_err(replica_failure)
}
