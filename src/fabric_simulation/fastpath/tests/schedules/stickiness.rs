//! Leader stickiness in the executed fast-path world: a follower that still hears its leader
//! refuses another replica's pre-vote, so a lone timeout raises no term.

use super::*;

/// `view_straddle_three` without the lapse: node-2 still hears node-0 when node-1 times out.
fn view_straddle_three_while_node_2_hears_the_leader() -> Vec<super::super::super::Directive> {
    let marker_reply = "raft-append-reply:t2:true:m4";
    let mut script = elect(0);
    script.extend([
        choose("timeout:node-1"),
        settle_holding(&[">node-0", "install", marker_reply]),
        choose("submit:op-0"),
        settle_holding(&["raft&>node-0", "raft-append:t1", "install", marker_reply]),
        settle_holding(&["raft&>node-0", "raft-append:t1"]),
        choose("submit:op-1"),
        settle_holding(&["raft&>node-0", "raft-append:t1"]),
        settle(),
    ]);
    script
}

// r[verify molten.consensus.raft_leader_stickiness]
#[test]
fn a_follower_that_hears_its_leader_refuses_a_pre_vote_and_no_term_rises() {
    let voters = molten_raft_core::model::StaticVoterCount::Three;
    let run = scripted(voters, 2, None, &view_straddle_three_while_node_2_hears_the_leader());
    assert!(run.is_safe(), "{}", describe(&run));
    let schedule = run.schedule();
    assert!(
        schedule.iter().any(|choice| choice == "deliver:raft-pre-vote-reply:t2:false:node-2>node-1"),
        "node-2 refuses node-1's pre-vote: {}",
        describe(&run)
    );
    let raised = schedule.iter().find(|choice| choice.contains(":t2") && !choice.contains("raft-pre-vote"));
    assert_eq!(raised, None, "no replica reaches term 2: {}", describe(&run));
    assert!(
        run.fast_decisions.iter().all(|decision| decision.view == 1),
        "node-1 never leads: {}",
        describe(&run)
    );
}
