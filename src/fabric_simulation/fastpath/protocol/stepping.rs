//! One `molten-raft-core` step at one replica, its effects, and the fast-path consequences: a new
//! term pauses the acceptance log, leadership starts a coordinator, and commits reach the
//! application ledger and the recovery gate.

impl super::super::model::cluster::FastPathWorld {
    /// Apply `event` at `node` through the canonical kernel binding; a refused step changes
    /// nothing.
    pub(in super::super) fn raft_event(&mut self, node: usize, event: molten_raft_core::model::ReplicaEvent) {
        if !self.nodes[node].is_up || self.nodes[node].is_draining {
            return;
        }
        let transition = match crate::fabric_consistency::raft::apply_replica_event(&self.nodes[node].raft, event) {
            Ok(transition) => transition,
            Err(_) => return self.count("raft-step-refused"),
        };
        self.nodes[node].raft = transition.next;
        for effect in transition.effects {
            self.raft_effect(node, effect);
        }
        self.after_raft_step(node);
    }

    fn raft_effect(&mut self, node: usize, effect: molten_raft_core::model::ReplicaEffect) {
        match effect {
            molten_raft_core::model::ReplicaEffect::Send { envelope } => match self.node_index(&envelope.to) {
                Some(to) => self.send(node, to, super::super::model::wire::Payload::Raft(Box::new(envelope))),
                None => self.count("raft-send-unknown-peer"),
            },
            molten_raft_core::model::ReplicaEffect::ApplyCommitted { entries } => {
                for entry in &entries {
                    self.apply_committed(node, entry);
                }
            }
            molten_raft_core::model::ReplicaEffect::ProposalOutcome {
                request_ref,
                disposition: molten_raft_core::model::ProposalDisposition::Committed,
                ..
            } => self.original_committed(node, &request_ref),
            _ => {}
        }
    }

    /// Learn the term's leader, join a newer view, follow leadership, and try recovery.
    pub(in super::super) fn after_raft_step(&mut self, node: usize) {
        let raft = &self.nodes[node].raft;
        let is_leader = raft.role == molten_raft_core::model::ReplicaRole::Leader;
        let leader = raft.leader_id.as_deref().and_then(|leader| self.node_index(leader));
        let term = raft.current_term;
        if let Some(leader) = leader.or(is_leader.then_some(node)) {
            self.nodes[node].view_leaders.insert(term, leader);
        }
        if let Err(failure) = self.join_view(node) {
            self.count(&format!("join-view-refused:{failure}"));
        }
        self.sync_leadership(node);
        self.progress_recovery(node);
    }
}
