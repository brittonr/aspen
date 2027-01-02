//! Scenario steps over a running cluster: elect a leader, flip a switch, submit puts and wait for
//! their answers, and settle the cluster so every running follower holds the leader's committed
//! log. Each step waits on published state, never on elapsed time.

#![cfg(test)]

use super::super::*;

type State = super::super::codec::state::NodeSnapshot;
type States = std::collections::BTreeMap<&'static str, State>;

/// Whether `state` leads with its view resumed: an active shell's recovery marker committed and its
/// view installed at the term, or, without a live fast path, an entry of the term committed.
fn is_resumed(state: &State) -> bool {
    if state.shell.is_active {
        return state.shell.phase == "normal" && state.shell.view == state.term;
    }
    state.log.iter().any(|entry| entry.term == state.term && entry.is_committed)
}

impl super::super::cluster::Ensemble {
    /// Campaign `leader` and wait until it leads a resumed view and every running follower
    /// follows that term (and, with a live fast path, installed its view). No timer fires on its
    /// own here, so the other running voters are first told that their minimum election timeout
    /// passed without leader contact: they then grant `leader`'s pre-vote even while an earlier
    /// leader still runs, as they would once its messages stopped reaching them in time.
    pub(in super::super) fn elect(&mut self, leader: &'static str) -> State {
        for voter in self.live().into_iter().filter(|node_id| *node_id != leader) {
            self.apply(voter, &super::super::codec::script::Command::Lapse);
        }
        self.apply(leader, &super::super::codec::script::Command::Campaign);
        let elected =
            self.wait(leader, WaitGoal("leading a resumed view"), |state| state.role == ReplicaRole::Leader && is_resumed(state));
        for follower in self.live().into_iter().filter(|node_id| *node_id != leader) {
            self.wait(follower, WaitGoal("following the elected view"), |state| {
                let is_installed = !state.shell.is_active || state.shell.view == elected.term;
                state.term == elected.term && is_installed
            });
        }
        elected
    }

    pub(in super::super) fn set(&mut self, node_id: &'static str, switch: super::super::codec::script::Switch, is_on: bool) {
        self.apply(node_id, &super::super::codec::script::Command::Set(switch, is_on));
    }

    pub(in super::super) fn submit(&mut self, node_id: &'static str, puts: &[super::super::codec::script::Put], when: super::super::codec::script::When) {
        self.apply(node_id, &super::super::codec::script::Command::Submit {
            puts: puts.to_vec(),
            when,
        });
    }

    /// Wait for `node_id`'s answer to `put`.
    pub(in super::super) fn answer(&self, node_id: &'static str, put: &super::super::codec::script::Put) -> super::super::codec::state::Reply {
        let request_ref = put.request_ref();
        let state = self.wait(node_id, WaitGoal("a client answer"), |state| state.reply(&request_ref).is_some());
        state.reply(&request_ref).cloned().expect("the awaited answer")
    }

    /// Submit `put` through `node_id` now and wait for its answer.
    pub(in super::super) fn put(&mut self, node_id: &'static str, put: &super::super::codec::script::Put) -> super::super::codec::state::Reply {
        self.submit(node_id, std::slice::from_ref(put), super::super::codec::script::When::Now);
        self.answer(node_id, put)
    }

    /// Wait until `leader` committed its whole log and every running follower holds exactly that
    /// committed log; the states of every running node.
    pub(in super::super) fn settle(&self, leader: &'static str) -> States {
        let settled = self.wait(leader, WaitGoal("its whole log committed"), |state| {
            state.role == ReplicaRole::Leader && state.commit_index == state.last_index()
        });
        self.live()
            .into_iter()
            .map(|node_id| {
                if node_id == leader {
                    return (node_id, settled.clone());
                }
                let state = self.wait(node_id, WaitGoal("the leader's committed log"), |state| {
                    state.commit_index == settled.commit_index && state.last_index() == settled.commit_index
                });
                (node_id, state)
            })
            .collect()
    }
}

/// Every node in `states` committed exactly `expected`, in order, each once.
pub(in super::super) fn assert_converged(states: &States, expected: &[String]) {
    for (node_id, state) in states {
        assert_eq!(state.commands(), expected, "{node_id} committed the agreed commands in order");
    }
}

/// Every running service stayed up and fault-free.
pub(in super::super) fn assert_shells_healthy(states: &States) {
    for (node_id, state) in states {
        assert_eq!(state.shell.supervision, "running", "{node_id} supervision");
        assert!(state.shell.is_active, "{node_id} runs the fast path");
        assert_eq!(state.shell.fault, "", "{node_id} fast path fault");
        assert!(state.shell.has_table, "{node_id} keeps its fast-acceptance table");
    }
}

pub(in super::super) fn refs(puts: &[&super::super::codec::script::Put]) -> Vec<String> {
    puts.iter().map(|put| put.request_ref()).collect()
}
