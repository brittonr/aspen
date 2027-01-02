//! The world: replicas, frames in flight, the client workload, the remaining fault budget, and the
//! evidence the oracles judge.

/// One fast commit: workload operation `operation` decided at command `position` in `view`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FastDecision {
    pub view: u64,
    pub position: usize,
    pub operation: usize,
}

/// What the oracles judge besides the replicas themselves.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in super::super) struct Evidence {
    pub fast_decisions: Vec<FastDecision>,
    /// The recovered operations each view's leader agreed, in order, beyond its base log.
    pub agreed: std::collections::BTreeMap<u64, Vec<usize>>,
    /// The command positions each view's marker seals.
    pub sealed: std::collections::BTreeMap<u64, usize>,
    /// Committed replies a coordinator delivered for an operation it had already replied to.
    pub duplicate_replies: u64,
    pub counters: std::collections::BTreeMap<String, u64>,
}

pub struct FastPathWorld {
    pub(in super::super) input: super::super::model::config::FastPathWorldInput,
    pub(in super::super) quorums: molten_fastpath_core::envelope::DerivedQuorums,
    pub(in super::super) recovery_quorums: molten_fastpath_core::acceleration::recover::RecoveryQuorums,
    pub(in super::super) workload: Vec<super::super::model::names::WorkloadOperation>,
    pub(in super::super) catalog: super::super::model::membership::EntryCatalog,
    pub(in super::super) nodes: Vec<super::super::model::host::Node>,
    pub(in super::super) frames: std::collections::BTreeMap<u64, super::super::model::wire::Frame>,
    pub(in super::super) next_frame: u64,
    pub(in super::super) isolated: Option<usize>,
    pub(in super::super) submitted: std::collections::BTreeSet<usize>,
    pub(in super::super) cancelled: std::collections::BTreeSet<usize>,
    pub(in super::super) budget: super::super::model::config::FaultBudget,
    pub(in super::super) evidence: Evidence,
}

#[derive(Clone, Copy)]
pub(in super::super) struct FrameRoute {
    pub(in super::super) from: usize,
    pub(in super::super) to: usize,
}

#[derive(Clone, Copy)]
pub(in super::super) struct OperationIndex(pub(in super::super) usize);

#[derive(Clone, Copy)]
pub(in super::super) struct LeaderIndex(pub(in super::super) usize);

impl FastPathWorld {
    /// Admit the input, start the Raft group, and open every replica's acceptance log in view 0.
    pub fn new(input: super::super::model::config::FastPathWorldInput) -> crate::failures::Result<Self> {
        let issues = super::super::model::config::validate_world_input(&input);
        if !issues.is_empty() {
            return Err(crate::failures::Failure::invalid_harness(format!("fast-path world denied: {issues:?}")));
        }
        let voters = usize::try_from(input.voters.voters())
            .map_err(|_| crate::failures::Failure::invalid_harness("voter count exceeds usize"))?;
        let quorums = molten_fastpath_core::envelope::derive_quorums(input.voters.voters())
            .ok_or_else(|| crate::failures::Failure::invalid_harness("fast-path quorums are not derivable"))?;
        let ids: Vec<String> = (0..voters).map(super::super::model::names::node_id).collect();
        let states = super::super::model::membership::start_group(input.voters, &ids)?;
        let workload: Vec<super::super::model::names::WorkloadOperation> =
            (0..input.operations).map(super::super::model::names::workload_operation).collect();
        let catalog = super::super::model::membership::EntryCatalog::new(
            workload.iter().map(|operation| operation.command_content_ref.clone()),
        );
        debug_assert_eq!(ids.len(), voters);
        debug_assert_eq!(states.len(), voters);
        Ok(Self {
            recovery_quorums: molten_fastpath_core::acceleration::recover::RecoveryQuorums {
                replicas: ids.into_iter().collect(),
                quorums,
            },
            nodes: states
                .into_iter()
                .map(|state| super::super::model::host::Node::new(state, input.inflight_bound))
                .collect(),
            budget: input.budget,
            input,
            quorums,
            workload,
            catalog,
            frames: std::collections::BTreeMap::new(),
            next_frame: 0,
            isolated: None,
            submitted: std::collections::BTreeSet::new(),
            cancelled: std::collections::BTreeSet::new(),
            evidence: Evidence::default(),
        })
    }

    pub(in super::super) fn has_defect(&self, defect: super::super::model::config::FastPathDefect) -> bool {
        self.input.defect == Some(defect)
    }

    pub(in super::super) fn count(&mut self, counter: &str) {
        let value = self.evidence.counters.entry(counter.to_owned()).or_insert(0);
        *value = value.saturating_add(1);
    }

    /// The replica with `id`, if it is a member.
    pub(in super::super) fn node_index(&self, id: &str) -> Option<usize> {
        self.nodes.iter().position(|node| node.id == id)
    }

    /// The workload index of the operation whose command ref is `command_ref`.
    pub(in super::super) fn operation_index(&self, command_ref: &str) -> Option<usize> {
        self.workload.iter().position(|operation| operation.identity.command_ref == command_ref)
    }

    /// The workload index of the operation proposed under `request_ref`.
    pub(in super::super) fn request_index(&self, request_ref: &str) -> Option<usize> {
        self.workload.iter().position(|operation| operation.request_ref == request_ref)
    }

    /// Queue a frame unless its receiver is down or draining; the oldest frame is lost on overflow.
    pub(in super::super) fn send(&mut self, route: FrameRoute, payload: super::super::model::wire::Payload) {
        let is_receiving = self.nodes.get(route.to).is_some_and(|node| node.is_up && !node.is_draining);
        if !is_receiving {
            self.count("frame-to-unavailable-replica");
            return;
        }
        if self.frames.len() >= super::super::model::config::MAX_FRAMES_IN_FLIGHT {
            self.frames.pop_first();
            self.count("frame-overflow");
        }
        self.frames.insert(self.next_frame, super::super::model::wire::Frame {
            from: route.from,
            to: route.to,
            payload,
        });
        self.next_frame = self.next_frame.saturating_add(1);
    }

    /// Send to every other replica.
    pub(in super::super) fn broadcast(&mut self, from: usize, payload: &super::super::model::wire::Payload) {
        for to in (0..self.nodes.len()).filter(|to| *to != from) {
            self.send(FrameRoute { from, to }, payload.clone());
        }
    }

    /// Whether an active replica leads the highest term any active replica has reached.
    pub(in super::super) fn has_current_leader(&self) -> bool {
        let active = || self.nodes.iter().filter(|node| node.is_up && !node.is_draining);
        let term = active().map(|node| node.raft.current_term).max().unwrap_or_default();
        active().any(|node| {
            node.raft.role == molten_raft_core::model::ReplicaRole::Leader && node.raft.current_term == term
        })
    }

    /// Nothing is in flight and nobody leads: only an election timer can make progress, so firing
    /// one spends no fault budget.
    pub(in super::super) fn is_idle_and_leaderless(&self) -> bool {
        self.frames.is_empty() && !self.has_current_leader()
    }

    /// Whether the partition holds `frame` back.
    pub(in super::super) fn is_partitioned(&self, frame: &super::super::model::wire::Frame) -> bool {
        self.isolated.is_some_and(|isolated| (frame.from == isolated) != (frame.to == isolated))
    }

    /// Every replica's committed workload operations, by command position.
    pub(in super::super) fn committed_projections(&self) -> Vec<Vec<usize>> {
        self.nodes.iter().map(|node| self.catalog.command_projection(&node.raft)).collect()
    }

    pub fn fast_decisions(&self) -> &[FastDecision] {
        &self.evidence.fast_decisions
    }

    /// A content ref over the observable state after a step, for replay comparison.
    pub(in super::super) fn state_ref(&self) -> String {
        let mut material = format!("frames:{}\nfast:{}\n", self.frames.len(), self.evidence.fast_decisions.len());
        for node in &self.nodes {
            material.push_str(&format!(
                "{}:{}:{}:{}:{}:{}:{}:{}\n",
                node.id,
                node.is_up,
                node.raft.current_term,
                node.raft.role.as_str(),
                node.raft.commit_index,
                node.raft.log.len(),
                node.log.accepted().len(),
                node.is_paused()
            ));
        }
        crate::fabric_simulation::blake3_ref(material.as_bytes())
    }
}
