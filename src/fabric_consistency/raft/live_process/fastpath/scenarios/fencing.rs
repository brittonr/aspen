//! Fencing of fast-path frames across three processes. After node B takes over a new term, node C
//! refuses node A's replayed `Accept` of the previous term, B's `Accept` under a stale fencing
//! epoch and under another group's binding, and A's current-term `Accept` as a non-leader: none
//! enters C's acceptance order or any base log. B's own current `Accept` is accepted and commits
//! fast.

use super::super::*;

type Put = super::super::codec::script::Put;
type Forgery = super::super::codec::script::Forgery;

// r[verify molten.consensus.fast_path_acceleration.recovery]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn three_processes_fence_stale_term_stale_epoch_foreign_and_non_leader_fast_frames() {
    let [a, b, c] = [VOTERS[0], VOTERS[1], VOTERS[2]];
    let mut cluster =
        super::super::cluster::Ensemble::start("fastpath-live-fencing", THREE_STATIC_VOTERS, super::super::codec::script::Shell::Admitted);
    cluster.elect(a);
    cluster.set(a, super::super::codec::script::Switch::FastFirst, true);
    let first = Put::new("fencing-first", PutKey("k1"));
    assert!(cluster.put(a, &first).is_before_base_commit, "the first term commits fast");
    cluster.settle(a);
    let term = cluster.elect(b).term;
    let before = cluster.wait(c, WaitGoal("the new view installed"), |state| state.shell.view == term);
    assert!(before.shell.accepted.is_empty(), "the new view starts with an empty acceptance order");

    cluster.apply(a, &super::super::codec::script::Command::Replay { to: c.to_owned() });
    let forgeries = [(b, Forgery::StaleFencing), (b, Forgery::ForeignGroup), (a, Forgery::NotLeader)];
    for (from, forgery) in forgeries {
        cluster.apply(from, &super::super::codec::script::Command::Forge {
            to: c.to_owned(),
            forgery,
        });
    }
    let refused = before.shell.counters.frames_rejected + u64::try_from(forgeries.len() + 1).expect("frame count");
    let fenced = cluster.wait(c, WaitGoal("every fenced frame refused"), |state| {
        state.shell.counters.frames_rejected >= refused
    });
    assert!(fenced.shell.accepted.is_empty(), "no fenced frame was accepted: {:?}", fenced.shell.accepted);
    assert_eq!(fenced.shell.view, term, "fenced frames left the view alone");

    cluster.set(b, super::super::codec::script::Switch::FastFirst, true);
    let current = Put::new("fencing-current", PutKey("k2"));
    assert!(cluster.put(b, &current).is_before_base_commit, "the current leader's Accept commits fast");
    let settled = cluster.settle(b);
    assert_eq!(settled[c].shell.accepted, vec![current.request_ref()], "C accepted only the current Accept");
    super::steps::assert_converged(&settled, &super::steps::refs(&[&first, &current]));
    let forged: Vec<String> = forgeries
        .iter()
        .map(|(from, forgery)| super::super::support::profile::request_ref(&super::super::act::forged_session(from, *forgery), 1))
        .collect();
    for state in settled.values() {
        assert!(forged.iter().all(|request_ref| state.index_of(request_ref).is_none()), "no forged put commits");
    }
    super::steps::assert_shells_healthy(&cluster.stop());
}
