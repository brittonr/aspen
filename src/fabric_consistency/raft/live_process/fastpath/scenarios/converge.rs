//! Fast and original paths converge across three processes. With base responses held while a fast
//! attempt is undecided, two puts commit fast (answered before the base log commits them), a
//! conflicting pair commits once fast and once on the original path, and every node commits the
//! same commands in the leader's acceptance order, each exactly once. A non-leader's forged
//! `Accept` is refused, and a reordered pair of `Accept` frames to one follower makes both attempts
//! fall back instead of committing fast, while the base log still commits them in order.

use super::super::*;

type Put = super::super::codec::script::Put;
type Command = super::super::codec::script::Command;

// r[verify molten.consensus.fast_path_acceleration.dual_path]
// r[verify molten.consensus.fast_path_acceleration.recovery]
// r[verify molten.consensus.fast_path_acceleration.validation]
#[test]
fn three_children_unify_fast_and_original_paths_and_refuse_reordered_and_forged_frames() {
    let [a, b, c] = [VOTERS[0], VOTERS[1], VOTERS[2]];
    let mut cluster =
        super::super::cluster::Ensemble::start("fastpath-live-converge", THREE_STATIC_VOTERS, super::super::codec::script::Shell::Admitted);
    let elected = cluster.elect(a);
    assert_eq!(elected.markers().len(), 1, "the first term's recovery commits one marker");
    cluster.set(a, super::super::codec::script::Switch::FastFirst, true);
    let fast = [Put::new("converge-f1", PutKey("k1")), Put::new("converge-f2", PutKey("k2"))];
    for put in &fast {
        let reply = cluster.put(a, put);
        assert_eq!(reply.outcome, "committed");
        assert!(reply.is_before_base_commit, "the fast path answers before the base commit");
    }
    let pair = [Put::new("converge-c1", PutKey("k3")), Put::new("converge-c2", PutKey("k3"))];
    cluster.submit(a, &pair, super::super::codec::script::When::Now);
    let (first, second) = (cluster.answer(a, &pair[0]), cluster.answer(a, &pair[1]));
    assert_eq!((first.outcome.as_str(), second.outcome.as_str()), ("committed", "committed"));
    assert!(first.is_before_base_commit, "the first of a conflicting pair commits fast");
    assert!(!second.is_before_base_commit, "the conflicting second commits on the original path");
    let settled = cluster.settle(a);
    assert_eq!(settled[a].shell.counters.fast_commits, 3);
    assert!(settled[a].shell.counters.conflicts >= 1, "the conflict was classified");

    let rejected = settled[c].shell.counters.frames_rejected;
    let forgery = super::super::codec::script::Forgery::NotLeader;
    cluster.apply(b, &Command::Forge {
        to: c.to_owned(),
        forgery,
    });
    let refused = cluster.wait(c, WaitGoal("the forged frame refused"), |state| {
        state.shell.counters.frames_rejected > rejected
    });
    let forged = super::super::support::profile::request_ref(&super::super::act::forged_session(b, forgery), 1);
    assert!(!refused.shell.accepted.contains(&forged), "a non-leader's Accept is never accepted");

    let fallbacks = settled[a].shell.counters.fallbacks;
    cluster.apply(a, &Command::SwapAccepts { to: c.to_owned() });
    let swapped = [Put::new("converge-r1", PutKey("k5")), Put::new("converge-r2", PutKey("k6"))];
    cluster.submit(a, &swapped, super::super::codec::script::When::Now);
    for put in &swapped {
        let reply = cluster.answer(a, put);
        assert_eq!(reply.outcome, "committed");
        assert!(!reply.is_before_base_commit, "a reordered Accept never commits fast");
    }
    let settled = cluster.settle(a);
    let order = &settled[c].shell.accepted;
    let position = |put: &Put| order.iter().position(|accepted| *accepted == put.request_ref()).expect("accepted by C");
    assert!(position(&swapped[1]) < position(&swapped[0]), "C accepted the swapped pair reversed: {order:?}");
    assert_eq!(settled[a].shell.counters.fast_commits, 3, "no fast commit across the reordered pair");
    assert!(settled[a].shell.counters.fallbacks >= fallbacks + 2, "both reordered attempts fell back");

    let expected = super::steps::refs(&[&fast[0], &fast[1], &pair[0], &pair[1], &swapped[0], &swapped[1]]);
    super::steps::assert_converged(&settled, &expected);
    assert!(settled.values().all(|state| !state.commands().contains(&forged)), "the forged put never commits");
    assert_eq!(settled[a].replies.len(), expected.len(), "one answer per put");
    assert!(settled[a].shell.counters.duplicates_suppressed >= 3, "each fast commit's base commit is suppressed");
    assert!(settled.values().all(|state| state.wire.sent > 0), "every node used its fast-path wire");
    super::steps::assert_shells_healthy(&cluster.stop());
}
