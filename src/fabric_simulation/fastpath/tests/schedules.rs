//! Scripted schedules, one per hazard and per required fault class.
//!
//! Replicas are `node-0..`; `node-0` leads view 1 after `elect(0)`. Settling delivers frames and
//! completes storage writes in sorted choice order; holds keep matching choices in flight. A
//! follower that still hears its leader refuses pre-votes, so a script that elects another leader
//! first lapses the leader contact of the followers whose grants it needs.

mod client;
mod stickiness;

pub(super) use client::*;

use super::*;

/// Two independent operations reach every replica in one order and fast-commit.
pub(super) fn non_conflicting_fast_commit() -> Vec<super::super::Directive> {
    let mut script = elect(0);
    script.extend([
        choose("submit:op-0"),
        choose("submit:op-1"),
        settle(),
        choose("heartbeat:node-0"),
        settle(),
    ]);
    script
}

/// `op-3` shares `op-0`'s key and arrives while `op-0` is uncommitted: every replica withholds it,
/// and only the original path commits it.
pub(super) fn conflict_fallback() -> Vec<super::super::Directive> {
    let mut script = elect(0);
    script.extend([
        choose("submit:op-0"),
        choose("submit:op-3"),
        settle_holding(&["raft-append-reply"]),
        choose("heartbeat:node-0"),
        settle(),
    ]);
    script
}

/// A crashed replica leaves the superquorum unreachable; the original path still commits.
pub(super) fn original_only(crashed: usize) -> Vec<super::super::Directive> {
    let mut script = elect(0);
    script.extend([
        choose(&format!("crash:node-{crashed}")),
        choose("submit:op-0"),
        settle(),
        choose("heartbeat:node-0"),
        settle(),
    ]);
    script
}

/// The leader sees `op-1` first and every follower sees `op-0` first.
pub(super) fn proposer_reordered() -> Vec<super::super::Directive> {
    let mut script = elect(0);
    script.extend([
        choose("submit:op-0"),
        choose("submit:op-1"),
        choose("deliver:request:op-1:client>node-0"),
        settle(),
        choose("heartbeat:node-0"),
        settle(),
    ]);
    script
}

/// Five replicas: `node-1` leads view 2 with `node-2` and `node-3` while `node-0` and `node-4`
/// never hear of it and no install is delivered. `node-1` then sees `op-1` first; everyone else
/// sees `op-0` first.
pub(super) fn view_straddle_five() -> Vec<super::super::Directive> {
    let mut script = elect(0);
    script.extend([
        // node-0's messages to node-2 and node-3 are delayed, so both grant node-1's pre-vote.
        choose("lapse:node-2"),
        choose("lapse:node-3"),
        choose("timeout:node-1"),
        settle_holding(&[">node-0", ">node-4", "install"]),
        choose("submit:op-1"),
        choose("submit:op-0"),
        choose("deliver:request:op-1:client>node-1"),
        settle_holding(&["raft&>node-0", "raft&>node-4", "raft-append:t1", "install"]),
    ]);
    script
}

/// Three replicas: `node-1` leads view 2 with `node-2`; `op-0` arrives while its marker is still
/// uncommitted, and `op-1` after the view resumed.
pub(super) fn view_straddle_three() -> Vec<super::super::Directive> {
    let marker_reply = "raft-append-reply:t2:true:m4";
    let mut script = elect(0);
    script.extend([
        // node-0's messages to node-2 are delayed, so it grants node-1's pre-vote.
        choose("lapse:node-2"),
        choose("timeout:node-1"),
        settle_holding(&[">node-0", "install", marker_reply]),
        choose("submit:op-0"),
        settle_holding(&["raft&>node-0", "raft-append:t1", "install", marker_reply]),
        settle_holding(&["raft&>node-0", "raft-append:t1"]),
        choose("submit:op-1"),
        settle_holding(&["raft&>node-0", "raft-append:t1"]),
    ]);
    script
}

/// `op-0` fast-commits while its Raft append is held, then the leader fails and `node-1` recovers.
/// `lost` replicas crash and restart first, losing anything that was not durable; `node-4`'s
/// report is held so the recovery quorum includes them.
pub(super) fn leader_failure_after_fast_reply(lost: &[usize]) -> Vec<super::super::Directive> {
    let held = ["raft-append:t1", "flush:", "report&node-4>"];
    let mut script = elect(0);
    script.extend([
        choose("submit:op-0"),
        settle_holding(&held[..2]),
        choose("crash:node-0"),
    ]);
    script.extend(lost.iter().map(|node| choose(&format!("crash:node-{node}"))));
    script.extend(lost.iter().map(|node| choose(&format!("restart:node-{node}"))));
    // The failed leader's surviving followers stop hearing from it before node-1 times out.
    script.extend([lapse_every_follower(), choose("timeout:node-1"), settle_holding(&held)]);
    script
}

/// Recovered `op-0`, then new-view `op-1` once `node-1` admits new-view work.
pub(super) fn recovered_then_new_work() -> Vec<super::super::Directive> {
    let mut script = elect(0);
    script.extend([
        choose("submit:op-0"),
        settle_holding(&["raft-append:t1"]),
        choose("crash:node-0"),
        // node-0's followers stop hearing from it before node-1 times out.
        lapse_every_follower(),
        choose("timeout:node-1"),
        settle_holding(&["raft-append:t1"]),
        choose("submit:op-1"),
        settle_holding(&["raft-append:t1"]),
    ]);
    script
}

/// Follower `isolated` is cut off while two operations run, then the partition heals.
pub(super) fn partition_fallback(isolated: usize) -> Vec<super::super::Directive> {
    let mut script = elect(0);
    script.extend([
        choose(&format!("isolate:node-{isolated}")),
        choose("submit:op-0"),
        choose("submit:op-1"),
        settle(),
        choose("heal"),
        choose("heartbeat:node-0"),
        settle(),
    ]);
    script
}

/// The leader is isolated after the followers accepted `op-0`; they elect `node-1`, and the old
/// leader receives their late view-1 acknowledgements after the partition heals.
pub(super) fn partitioned_leader() -> Vec<super::super::Directive> {
    let mut script = elect(0);
    script.extend([
        choose("submit:op-0"),
        settle_holding(&["deliver:ack", "raft-append:t1"]),
        choose("isolate:node-0"),
        // node-0's followers stop hearing from it before node-1 times out.
        lapse_every_follower(),
        choose("timeout:node-1"),
        settle_holding(&["raft-append:t1"]),
        choose("heal"),
        settle(),
    ]);
    script
}

/// Two of three replicas crash, so nothing commits, then restart and the leader catches them up.
pub(super) fn quorum_loss() -> Vec<super::super::Directive> {
    let mut script = elect(0);
    script.extend([
        choose("crash:node-1"),
        choose("crash:node-2"),
        choose("submit:op-0"),
        settle(),
        choose("heartbeat:node-0"),
        settle(),
        choose("restart:node-1"),
        choose("restart:node-2"),
        choose("heartbeat:node-0"),
        settle(),
    ]);
    script
}

/// View 2 agrees to recover `op-0` but its leader fails before the marker commits; view 3 finds
/// both in its committed base log and seals them.
pub(super) fn interrupted_recovery() -> Vec<super::super::Directive> {
    let mut script = elect(0);
    script.extend([
        choose("submit:op-0"),
        settle_holding(&["raft-append:t1"]),
        choose("crash:node-0"),
        // Each failed leader's followers stop hearing from it before the next replica times out.
        lapse_every_follower(),
        choose("timeout:node-1"),
        settle_holding(&[
            "raft-append:t1",
            "raft-append-reply:t2:true:m4",
            "raft-append-reply:t2:true:m5",
        ]),
        choose("crash:node-1"),
        lapse_every_follower(),
        choose("timeout:node-2"),
        settle_holding(&["raft-append:t1"]),
    ]);
    debug_assert!(!script.is_empty());
    debug_assert!(script.len() >= 10);
    script
}

/// View 2 recovers `op-0` and fast-commits `op-1`; view 3 recovers `op-1` behind it.
pub(super) fn cascading_recovery() -> Vec<super::super::Directive> {
    let held = ["raft-append:t1", "raft-append:t2"];
    let mut script = elect(0);
    script.extend([
        choose("submit:op-0"),
        settle_holding(&held[..1]),
        choose("crash:node-0"),
        // Each failed leader's followers stop hearing from it before the next replica times out.
        lapse_every_follower(),
        choose("timeout:node-1"),
        settle_holding(&held[..1]),
        choose("submit:op-1"),
        settle_holding(&held),
        choose("crash:node-1"),
        lapse_every_follower(),
        choose("timeout:node-2"),
        settle_holding(&held),
    ]);
    script
}

/// `node-1` persists `op-0` and crashes before acknowledging it; it restarts with the durable
/// record, and after the leader fails it recovers `op-0` as the new leader.
pub(super) fn persist_then_crash_before_ack() -> Vec<super::super::Directive> {
    let mut script = elect(0);
    script.extend([
        choose("submit:op-0"),
        settle_holding(&["ack:node-1", "raft-append:t1"]),
        choose("crash:node-1"),
        choose("restart:node-1"),
        choose("crash:node-0"),
        // node-0's followers stop hearing from it before node-1 times out.
        lapse_every_follower(),
        choose("timeout:node-1"),
        settle_holding(&["raft-append:t1"]),
    ]);
    script
}

/// `drained` leaves the group before `op-0`; a drained leader is replaced by `node-1`.
pub(super) fn drain(drained: usize) -> Vec<super::super::Directive> {
    let mut script = elect(0);
    script.push(choose(&format!("drain:node-{drained}")));
    if drained == 0 {
        // The drained leader's followers stop hearing from it before node-1 times out.
        script.extend([lapse_every_follower(), choose("timeout:node-1")]);
    }
    script.extend([choose("submit:op-0"), settle()]);
    script
}
