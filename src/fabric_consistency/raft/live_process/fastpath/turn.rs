//! A child's bounded turn loop. Each turn applies the parent's next commands, retries a restarted
//! replica's rejoin when asked, handles at most one base event through the scripted switches, lets
//! an idle leader heartbeat, ticks the supervised fast-path service beside the replica, records
//! settled client replies, and publishes the node's state when it changed. No timer fires on its
//! own: elections and heartbeats happen only on a command or an idle turn, so every phase moves on
//! an observable state change.

use super::*;

type Outcome = molten_fastpath_core::acceleration::tether::NormalizedOutcome;

/// Turns one child runs before it fails closed.
const TURN_LIMIT: usize = 200_000;
/// Idle turns a leader waits before it heartbeats, so followers learn the commit index.
const HEARTBEAT_IDLE_TURNS: usize = 3;
/// Every this many turns a replica still recovering its admission retries the rejoin.
const REJOIN_RETRY_TURNS: usize = 10;
/// Turns a leader may defer base responses for an undecided fast attempt before it fails closed.
const FAST_HOLD_TURNS: usize = 600;

/// What a child owns once it is started.
pub(super) struct Parts {
    pub(super) node: super::child::Node,
    pub(super) ingress: ReplicaIngressPump,
    pub(super) wire: super::support::wire::IrohChannel,
    pub(super) storage: molten_node_host::node_state::DirectoryRoot,
    pub(super) shell: Option<super::child::Supervisor>,
}

/// A service's answer to one submission, polled by the child itself after every turn.
pub(super) type Answer = std::pin::Pin<Box<dyn Future<Output = Outcome>>>;

/// One submission waiting for its answer: the service's answer, or the base log's commit when the
/// child runs no service.
pub(super) struct Pending {
    pub(super) request_ref: String,
    pub(super) answer: Option<Answer>,
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Switches {
    pub(super) is_isolated: bool,
    pub(super) is_holding_entries: bool,
    pub(super) is_fast_first: bool,
    pub(super) is_canonical: bool,
    pub(super) is_rejoining: bool,
}

pub(super) struct Replica {
    pub(super) node_id: String,
    pub(super) run_directory: std::path::PathBuf,
    pub(super) parts: Parts,
    pub(super) switches: Switches,
    /// Base responses a fast-first leader holds while a fast attempt is undecided.
    deferred: std::collections::VecDeque<ReplicaEvent>,
    held_turns: usize,
    /// Base responses a canonical pre-candidate, candidate or leader holds per peer.
    canonical: std::collections::BTreeMap<String, std::collections::VecDeque<ReplicaEvent>>,
    /// Rounds of canonical responses handled, one response per peer each.
    rounds: usize,
    idle_turns: usize,
    turn: usize,
    /// The term through which this node's leader messages count as arriving too late: until its
    /// term rises past it, the node reports the lapse again before it judges each pre-vote.
    pub(super) lapsed_through: Option<u64>,
    pub(super) pending: Vec<Pending>,
    /// Submissions held back until this node leads a recovering term.
    pub(super) waiting: Vec<crate::fabric_consistency::fastpath::shell::FastPathOperation>,
    pub(super) replies: Vec<super::codec::state::Reply>,
    pub(super) commands_done: u64,
    pub(super) published: Vec<u8>,
}

impl Replica {
    pub(super) fn new(node_id: String, run_directory: std::path::PathBuf, parts: Parts) -> Self {
        Self {
            node_id,
            run_directory,
            parts,
            switches: Switches::default(),
            deferred: std::collections::VecDeque::new(),
            held_turns: 0,
            canonical: std::collections::BTreeMap::new(),
            rounds: 0,
            idle_turns: 0,
            turn: 0,
            lapsed_through: None,
            pending: Vec::new(),
            waiting: Vec::new(),
            replies: Vec::new(),
            commands_done: 0,
            published: Vec::new(),
        }
    }

    pub(super) async fn run(mut self) -> crate::failures::Result<()> {
        self.publish()?;
        for _turn in 0..TURN_LIMIT {
            if self.turn().await? {
                return self.finish().await;
            }
        }
        Err(crate::failures::Failure::invalid_harness("fast-path live child exhausted its bounded turns"))
    }

    /// One turn; true once the parent asked this child to stop.
    async fn turn(&mut self) -> crate::failures::Result<bool> {
        self.turn = self.turn.wrapping_add(1);
        while self.parts.node._control_receiver.try_recv().is_ok() {}
        if self.apply_commands().await? {
            return Ok(true);
        }
        self.retry_rejoin().await?;
        self.release_deferred().await?;
        match super::super::child::poll_event(&mut self.parts.ingress).await? {
            Some(received) => {
                self.idle_turns = 0;
                self.route(received.event).await?;
            }
            None => self.idle().await?,
        }
        if let Some(shell) = self.parts.shell.as_mut() {
            let _phase = shell.tick(&mut self.parts.node.service).await;
        }
        self.settle_replies().await?;
        self.publish()?;
        debug_assert!(!self.node_id.is_empty());
        debug_assert!(self.held_turns <= FAST_HOLD_TURNS);
        Ok(false)
    }

    pub(super) async fn handle(&mut self, event: ReplicaEvent) -> crate::failures::Result<()> {
        super::super::child::require_applied(self.parts.node.service.handle_event(event).await)
    }

    pub(super) fn state(&self) -> &ReplicaState {
        self.parts.node.service.state()
    }

    fn inflight(&self) -> usize {
        let node = self.parts.shell.as_ref().and_then(|shell| shell.service().node());
        node.map_or(0, crate::fabric_consistency::fastpath::shell::FastPathReplica::inflight_attempts)
    }

    fn is_holding_for_fast(&self) -> bool {
        self.switches.is_fast_first && self.state().role == ReplicaRole::Leader && self.inflight() > 0
    }

    async fn retry_rejoin(&mut self) -> crate::failures::Result<()> {
        let is_recovering = matches!(self.state().rejoin, ReplicaRejoin::Recovering(_));
        if self.switches.is_rejoining && is_recovering && self.turn.is_multiple_of(REJOIN_RETRY_TURNS) {
            let timer_ref = self.state().active_election_timer_ref.clone();
            self.handle(ReplicaEvent::ElectionTimeout { timer_ref }).await?;
        }
        Ok(())
    }

    /// Handle every held base response once no fast attempt is undecided; while one is, count the
    /// turn and fail closed past the hold bound.
    async fn release_deferred(&mut self) -> crate::failures::Result<()> {
        if self.deferred.is_empty() {
            self.held_turns = 0;
            return Ok(());
        }
        if self.is_holding_for_fast() {
            self.held_turns = self.held_turns.saturating_add(1);
            if self.held_turns > FAST_HOLD_TURNS {
                return Err(crate::failures::Failure::invalid_harness("a fast attempt never decided while base was held"));
            }
            return Ok(());
        }
        while let Some(event) = self.deferred.pop_front() {
            self.handle(event).await?;
        }
        Ok(())
    }

    async fn route(&mut self, event: ReplicaEvent) -> crate::failures::Result<()> {
        if self.switches.is_isolated || (self.switches.is_holding_entries && carries_entries(&event)) {
            return Ok(());
        }
        if self.is_holding_for_fast() || !self.deferred.is_empty() {
            self.deferred.push_back(event);
            return Ok(());
        }
        if self.is_lapsed_pre_vote(&event) {
            self.handle(ReplicaEvent::LeaderContactLapsed).await?;
        }
        let sender = if let ReplicaEvent::Message { envelope } = &event {
            Some(envelope.from.clone())
        } else {
            None
        };
        debug_assert!(!self.switches.is_isolated);
        debug_assert!(self.deferred.is_empty());
        match sender {
            Some(sender) if self.switches.is_canonical && self.is_collecting_responses() => {
                self.canonical.entry(sender).or_default().push_back(event);
                self.release_canonical().await
            }
            Some(_) | None => self.handle(event).await,
        }
    }

    /// Whether `event` is a pre-vote this node judges while its leader's messages count as late.
    fn is_lapsed_pre_vote(&self, event: &ReplicaEvent) -> bool {
        let ReplicaEvent::Message { envelope } = event else {
            return false;
        };
        let is_lapsed = self.lapsed_through.is_some_and(|term| self.state().current_term <= term);
        is_lapsed && matches!(envelope.message, Message::PreVote { .. })
    }

    /// Whether this replica collects responses from its peers: it leads, campaigns, or has a
    /// pre-vote round open.
    fn is_collecting_responses(&self) -> bool {
        let state = self.state();
        state.role != ReplicaRole::Follower || state.pre_vote.is_some()
    }

    /// Handle one held response per peer, in node order, for as long as every peer has one.
    async fn release_canonical(&mut self) -> crate::failures::Result<()> {
        let peers: Vec<String> =
            self.state().membership.voters.iter().filter(|voter| **voter != self.node_id).cloned().collect();
        while peers.iter().all(|peer| self.canonical.get(peer).is_some_and(|queue| !queue.is_empty())) {
            for peer in &peers {
                if let Some(event) = self.canonical.get_mut(peer).and_then(std::collections::VecDeque::pop_front) {
                    self.handle(event).await?;
                }
            }
            self.rounds = self.rounds.saturating_add(1);
        }
        Ok(())
    }

    /// Heartbeat as leader. In canonical mode, also handle base events until the heartbeat's whole
    /// round of responses has been handled, so the replica is quiescent once the command is done.
    pub(super) async fn heartbeat(&mut self) -> crate::failures::Result<()> {
        let rounds = self.rounds;
        self.handle(ReplicaEvent::HeartbeatTimeout).await?;
        if !self.switches.is_canonical || self.state().role != ReplicaRole::Leader {
            return Ok(());
        }
        for _turn in 0..FAST_HOLD_TURNS {
            if self.rounds > rounds {
                return Ok(());
            }
            if let Some(received) = super::super::child::poll_event(&mut self.parts.ingress).await? {
                self.route(received.event).await?;
            }
        }
        Err(crate::failures::Failure::invalid_harness("a canonical heartbeat round never completed"))
    }

    async fn idle(&mut self) -> crate::failures::Result<()> {
        self.idle_turns = self.idle_turns.saturating_add(1);
        let is_quiet = self.deferred.is_empty() && !self.switches.is_canonical && !self.switches.is_isolated;
        let is_due = self.idle_turns >= HEARTBEAT_IDLE_TURNS;
        if self.state().role == ReplicaRole::Leader && is_quiet && is_due {
            self.idle_turns = 0;
            return self.handle(ReplicaEvent::HeartbeatTimeout).await;
        }
        Ok(())
    }

    /// Publish the final state, stop the service, and close the wire, ingress, and node.
    async fn finish(mut self) -> crate::failures::Result<()> {
        self.publish()?;
        if let Some(shell) = self.parts.shell.as_mut() {
            shell.stop();
        }
        let Parts {
            mut node,
            ingress,
            wire,
            shell,
            storage: _,
        } = self.parts;
        drop(shell);
        wire.shutdown().await?;
        node.listener = Some(ingress.shutdown().await?);
        crate::fabric_consistency::raft::live_cluster::setup::try_close_node(node).await.map(|_| ())
    }
}

/// Whether `event` is an `AppendEntries` that carries log entries.
fn carries_entries(event: &ReplicaEvent) -> bool {
    matches!(event, ReplicaEvent::Message {
        envelope: ReplicaMessageEnvelope {
            message: Message::AppendEntries { entries, .. },
            ..
        }
    } if !entries.is_empty())
}
