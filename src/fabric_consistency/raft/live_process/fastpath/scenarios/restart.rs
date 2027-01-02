//! Durable restart of the fast-acceptance table across three processes. A command commits fast
//! while both followers hold it only in their fast-acceptance tables, every process is killed,
//! and every voter restarts from its durable roots. With the tables intact the restarted
//! followers restore the acceptance, and the next leader recovers the command into the base log
//! on every node exactly once. With the followers' tables removed before the restart (disk loss,
//! outside the failure model) nothing restores it and no node ever commits it: the durable table
//! is what carries a fast commit across a restart.

use super::super::*;

type Put = super::super::codec::script::Put;
type States = std::collections::BTreeMap<&'static str, super::super::codec::state::NodeSnapshot>;

/// Commit `fast` on the fast path alone, kill and restart every process (removing the followers'
/// tables first when `is_table_lost`), elect node B, and settle: the restarted followers' states
/// before the election and the settled states.
fn reboot_after_a_fast_commit(label: &str, fast: &Put, is_table_lost: bool) -> (States, States) {
    let [a, b, c] = [VOTERS[0], VOTERS[1], VOTERS[2]];
    let mut cluster = super::super::cluster::Ensemble::start(label, THREE_STATIC_VOTERS, super::super::codec::script::Shell::Admitted);
    cluster.elect(a);
    cluster.settle(a);
    for follower in [b, c] {
        cluster.set(follower, super::super::codec::script::Switch::HoldEntries, true);
    }
    assert!(cluster.put(a, fast).is_before_base_commit, "committed on the fast path alone");
    for follower in [b, c] {
        cluster.wait(follower, WaitGoal("the fast acceptance"), |state| state.shell.accepted.contains(&fast.request_ref()));
    }
    cluster.crash_all();
    if is_table_lost {
        cluster.lose_table(b);
        cluster.lose_table(c);
    }
    cluster.recover_all();
    for node_id in cluster.live() {
        cluster.set(node_id, super::super::codec::script::Switch::Rejoin, true);
    }
    let restored: States = cluster
        .live()
        .into_iter()
        .map(|node_id| (node_id, cluster.wait(node_id, WaitGoal("reconciled admission"), |state| !state.is_recovering)))
        .collect();
    cluster.elect(b);
    let settled = cluster.settle(b);
    super::steps::assert_shells_healthy(&settled);
    cluster.stop();
    debug_assert_eq!(restored.len(), settled.len());
    (restored, settled)
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn three_children_restore_the_fast_acceptance_table_across_a_full_reboot() {
    let fast = Put::new("restart-fast", PutKey("k1"));
    let (restored, settled) = reboot_after_a_fast_commit("fastpath-live-restart", &fast, false);
    for node_id in [VOTERS[1], VOTERS[2]] {
        assert!(restored[node_id].shell.has_table, "{node_id} reopened its table");
        assert!(restored[node_id].shell.accepted.contains(&fast.request_ref()), "{node_id} restored the acceptance");
    }
    super::steps::assert_converged(&settled, &[fast.request_ref()]);
    let counters = settled[VOTERS[1]].shell.counters;
    assert!(counters.recovered >= 1, "the restarted leader recovered the fast commit");
}

// r[verify molten.consensus.fast_path_acceleration.recovery]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn three_children_without_their_tables_lose_a_fast_commit_across_a_full_reboot() {
    let fast = Put::new("restart-lost", PutKey("k1"));
    let (restored, settled) = reboot_after_a_fast_commit("fastpath-live-restart-lost", &fast, true);
    for node_id in [VOTERS[1], VOTERS[2]] {
        assert!(restored[node_id].shell.accepted.is_empty(), "{node_id} restored nothing without its table");
    }
    for (node_id, state) in &settled {
        assert!(state.commands().is_empty(), "{node_id} never commits the unrecoverable command");
    }
}
