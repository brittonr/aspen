//! A synthetic three-replica group around the fast-path core: one base log that every node
//! observes, advanced by the test exactly as far as each scenario needs, and fast-path frames
//! routed between the nodes. Recovery markers, election no-ops, and client commands take real Raft
//! index slots.

type Entry = crate::fabric_consistency::raft::ReplicatedEntry;
type Frame = crate::fabric_consistency::fastpath::shell::FastPathFrame;
type Message = crate::fabric_consistency::fastpath::shell::FastPathMessage;
type Effect = crate::fabric_consistency::fastpath::shell::FastPathEffect;
type Proposal = crate::fabric_consistency::fastpath::shell::OriginProposal;
type Delivery = molten_fastpath_core::acceleration::tether::ExtensionDelivery;

pub(super) const A: &str = "node-a";
pub(super) const B: &str = "node-b";
pub(super) const C: &str = "node-c";
pub(super) const VOTERS: [&str; 3] = [A, B, C];
pub(super) const FENCING_EPOCH: u64 = 1;
pub(super) const CONFIG_EPOCH: u64 = 1;
const MAX_ROUTING_ROUNDS: usize = 16;

pub(super) fn group_ref() -> String {
    super::test_ref("synthetic-group-binding")
}

#[derive(Clone, Copy)]
pub(super) struct FrameRoute<'a> {
    pub(super) from: &'a str,
    pub(super) to: &'a str,
}

/// A node with any proposal buffer and tracking bound, in a fresh view.
pub(super) fn node_with<B>(node_id: &str, durability: super::MemoryAcceptance, bound: usize) -> super::Node<B>
where B: crate::fabric_consistency::fastpath::shell::ProposalBuffer + Default {
    let binding_ref = group_ref();
    let mut config = super::node_config(
        super::NodeBinding {
            node_id,
            group_binding_ref: &binding_ref,
        },
        &VOTERS,
    );
    config.max_tracked_operations = bound;
    crate::fabric_consistency::fastpath::shell::FastPathReplica::open(
        config,
        (durability, B::default(), super::FixedRoute::fast()),
        crate::fabric_consistency::fastpath::shell::FastPathOrigin {
            view: 0,
            records: Vec::new(),
            observed_index: 0,
            fencing_epoch: FENCING_EPOCH,
            config_epoch: CONFIG_EPOCH,
        },
    )
    .expect("fast-path node")
}

pub(super) fn frame(route: FrameRoute<'_>, term: u64, message: Message) -> Frame {
    Frame {
        group_binding_ref: group_ref(),
        from: route.from.to_owned(),
        to: route.to.to_owned(),
        term,
        fencing_epoch: FENCING_EPOCH,
        config_epoch: CONFIG_EPOCH,
        message,
    }
}

/// Three nodes over one synthetic base log. `leader` leads `term`; the others follow it.
pub(super) struct Trio<B = super::Fifo> {
    pub(super) nodes: std::collections::BTreeMap<String, super::Node<B>>,
    pub(super) leader: String,
    pub(super) term: u64,
    pub(super) log: Vec<Entry>,
    pub(super) commit: u64,
    /// Every effect any node produced, with the node that produced it, in order.
    pub(super) effects: Vec<(String, Effect)>,
    /// Nodes whose outbound and inbound fast-path frames are dropped.
    pub(super) isolated: std::collections::BTreeSet<String>,
    /// Frames the test holds back instead of delivering.
    pub(super) is_holding_frames: bool,
    pub(super) held: Vec<Frame>,
    /// How many of `effects` the base log has already consumed as proposals.
    proposed: usize,
}

impl Trio {
    pub(super) fn new() -> Self {
        Self::build(crate::fabric_consistency::fastpath::shell::MAX_TRACKED_OPERATIONS, &[])
    }
}

impl<B: crate::fabric_consistency::fastpath::shell::ProposalBuffer + Default> Trio<B> {
    /// Three nodes with the tracking bound `bound`; the durable tables of `failing` refuse writes.
    pub(super) fn build(bound: usize, failing: &[&str]) -> Self {
        let durability = |id: &str| super::MemoryAcceptance {
            is_failing: failing.contains(&id),
            ..super::MemoryAcceptance::default()
        };
        Self {
            nodes: VOTERS.iter().map(|id| ((*id).to_owned(), node_with(id, durability(id), bound))).collect(),
            leader: A.to_owned(),
            term: 0,
            log: Vec::new(),
            commit: 0,
            effects: Vec::new(),
            isolated: std::collections::BTreeSet::new(),
            is_holding_frames: false,
            held: Vec::new(),
            proposed: 0,
        }
    }

    pub(super) fn node(&self, id: &str) -> &super::Node<B> {
        self.nodes.get(id).expect("trio node")
    }

    pub(super) fn node_mut(&mut self, id: &str) -> &mut super::Node<B> {
        self.nodes.get_mut(id).expect("trio node")
    }

    fn base_view(&self, id: &str) -> crate::fabric_consistency::fastpath::shell::OriginView {
        let observed = self.node(id).observed_index();
        crate::fabric_consistency::fastpath::shell::OriginView {
            node_id: id.to_owned(),
            term: self.term,
            is_leader: id == self.leader,
            leader_id: Some(self.leader.clone()),
            fencing_epoch: FENCING_EPOCH,
            config_epoch: CONFIG_EPOCH,
            is_term_committed: self.log.iter().any(|entry| entry.term == self.term && entry.index <= self.commit),
            committed: self
                .log
                .iter()
                .filter(|entry| entry.index > observed && entry.index <= self.commit)
                .cloned()
                .collect(),
            is_gap: false,
        }
    }

    /// Every node observes the base log, then frames are routed until no node sends one.
    pub(super) fn observe(&mut self) {
        let ids: Vec<String> = self.nodes.keys().cloned().collect();
        for id in &ids {
            let view = self.base_view(id);
            self.node_mut(id).observe_origin(&view).expect("observe base");
        }
        self.route();
    }

    /// Collect every node's effects and deliver its frames until the group is quiet.
    pub(super) fn route(&mut self) {
        for _ in 0..MAX_ROUTING_ROUNDS {
            let mut frames = Vec::with_capacity(self.nodes.len());
            for (id, node) in &mut self.nodes {
                for effect in node.drain_effects() {
                    if let Effect::Send(frame) = &effect {
                        frames.push(frame.clone());
                    }
                    self.effects.push((id.clone(), effect));
                }
            }
            if frames.is_empty() {
                return;
            }
            for frame in frames {
                self.deliver(frame);
            }
        }
    }

    pub(super) fn deliver(&mut self, frame: Frame) {
        if self.isolated.contains(&frame.from) || self.isolated.contains(&frame.to) {
            return;
        }
        if self.is_holding_frames {
            self.held.push(frame);
            return;
        }
        if let Some(target) = self.nodes.get_mut(&frame.to) {
            target.on_frame(frame).expect("frame");
        }
    }

    /// A new election that `leader` wins in the next term: the no-op is appended, not committed.
    pub(super) fn elect(&mut self, leader: &str) {
        self.term = self.term.saturating_add(1);
        leader.clone_into(&mut self.leader);
        let index = self.next_index();
        self.log.push(Entry::leader_noop(molten_raft_core::model::LogPosition { index, term: self.term }));
        self.observe();
    }

    pub(super) fn next_index(&self) -> u64 {
        self.log.last().map_or(1, |entry| entry.index.saturating_add(1))
    }

    /// Append `proposal` as the leader's next entry of this term.
    pub(super) fn append(&mut self, proposal: &Proposal) {
        let index = self.next_index();
        self.log.push(Entry {
            index,
            term: self.term,
            request_ref: proposal.request_ref.clone(),
            command_ref: proposal.command_ref.clone(),
            command_schema_ref: proposal.command_schema_ref.clone(),
        });
    }

    /// Commit everything appended so far and let every node observe it.
    pub(super) fn commit_all(&mut self) {
        self.commit = self.log.last().map_or(0, |entry| entry.index);
        self.observe();
    }

    /// The leader crashes before the base engine receives its pending proposals: they never append.
    pub(super) fn lose_proposals(&mut self) {
        self.proposed = self.effects.len();
    }

    /// Every proposal effect not yet appended, in effect order, appended to the leader's log.
    pub(super) fn append_proposals(&mut self) -> Vec<Proposal> {
        let fresh: Vec<Proposal> = self
            .effects
            .iter()
            .skip(self.proposed)
            .filter_map(|(id, effect)| {
                if let Effect::Propose(proposal) = effect
                    && *id == self.leader
                {
                    Some(proposal.clone())
                } else {
                    None
                }
            })
            .collect();
        self.proposed = self.effects.len();
        for proposal in &fresh {
            self.append(proposal);
        }
        fresh
    }

    /// Run the current leader's recovery to resume: commit its no-op, collect reports, then
    /// append and commit the recovered commands and the marker.
    pub(super) fn recover(&mut self) {
        self.commit_all();
        self.observe();
        self.append_proposals();
        self.commit_all();
    }

    /// Elect `leader` and complete its recovery.
    pub(super) fn elect_and_resume(&mut self, leader: &str) {
        self.elect(leader);
        self.recover();
    }

    /// Submit through the leader and route the fan-out.
    pub(super) fn submit(&mut self, operation: &super::Operation, key: &str) {
        let leader = self.leader.clone();
        let command = super::put(operation, key);
        self.node_mut(&leader).submit(operation.clone(), command, FENCING_EPOCH);
        self.route();
    }

    /// Deliveries any node produced for `operation`.
    pub(super) fn deliveries_of(&self, operation: &super::Operation) -> Vec<Delivery> {
        self.effects
            .iter()
            .filter_map(|(_, effect)| {
                if let Effect::Deliver(delivery) = effect
                    && delivery.operation == *operation
                {
                    Some(delivery.clone())
                } else {
                    None
                }
            })
            .collect()
    }

    /// The committed command projection of the base log.
    pub(super) fn committed_commands(&self) -> Vec<String> {
        let committed: Vec<Entry> = self.log.iter().filter(|entry| entry.index <= self.commit).cloned().collect();
        command_positions(&committed).into_iter().map(|(_, entry)| entry.command_ref).collect()
    }
}

/// The command-sequence projection of `entries`: each command entry with its one-based position,
/// skipping election no-ops and recovery markers.
pub(super) fn command_positions(entries: &[Entry]) -> Vec<(usize, Entry)> {
    let marker = crate::fabric_consistency::fastpath::shell::marker_schema_ref().expect("marker schema");
    let commands = entries
        .iter()
        .filter(|entry| crate::fabric_consistency::fastpath::shell::is_command_entry(entry, &marker));
    commands.cloned().enumerate().map(|(offset, entry)| (offset + 1, entry)).collect()
}
