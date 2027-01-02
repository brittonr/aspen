//! The functional core of one replica's fast-path shell: the replica's durable acceptance log, the
//! leader's attempts, proposal order, recovery, and exactly-once delivery, driven by base-replica
//! observations, client submissions, and fast-path frames, and answering with effects the
//! imperative service executes in order.
//!
//! `accept` is the replica side: persist before acknowledge, frame admission by term and epoch,
//! pause on a new term, install a resumed view; `commit` follows the base log. Under `leader/`
//! (flat module paths), `lead` feeds each submission to the base engine in exactly its acceptance
//! order, or the term's proposer promise is broken; `settle` converges both paths; `recover` holds
//! client work until the recovery marker commits; `tally` records view-boundary evidence.

mod accept;
mod commit;
mod leader;
mod seams;
mod signals;

pub use leader::lead::QueuedProposal;
pub use seams::*;
pub use signals::*;

type Operation = molten_fastpath_core::quorate::OperationIdentity;
type Command = molten_fastpath_core::acceleration::charter::BoundCommand;
type Ledger = molten_fastpath_core::quorate::ApplicationLedger;
type Gate = molten_fastpath_core::acceleration::recover::RecoveryGate;
type Persisted = molten_fastpath_core::acceleration::accept::PersistedAcceptance;
type Payload = molten_fastpath_core::acceleration::ledger::EvidencePayload;
type FallbackClass = molten_fastpath_core::acceleration::ledger::FallbackClass;
type Entry = crate::fabric_consistency::raft::ReplicatedEntry;

/// The most session operations one shell instance tracks; past it the shell fails closed to the
/// original path: no further fast acceptance or attempt, and every new submission goes to the base
/// engine alone. A started service binds exactly this bound.
pub const MAX_TRACKED_OPERATIONS: usize = 65_536;
/// The most client submissions a leader holds while recovery pauses new-view work.
pub const MAX_HELD_SUBMISSIONS: usize = 64;

/// One replica's binding inside the admitted composite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastPathConfig {
    pub node_id: String,
    pub group_binding_ref: String,
    pub voters: std::collections::BTreeSet<String>,
    pub quorums: molten_fastpath_core::envelope::DerivedQuorums,
    pub contract: molten_fastpath_core::acceleration::charter::ConflictClassifierContract,
    pub resources: molten_fastpath_core::acceleration::blueprint::ResourceEnvelope,
    /// The tracking bound; [`MAX_TRACKED_OPERATIONS`] for every started service.
    pub max_tracked_operations: usize,
}

/// Where a node starts: its durable acceptance records and the base replica's position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FastPathOrigin {
    pub view: u64,
    pub records: Vec<(Persisted, Command)>,
    pub observed_index: u64,
    pub fencing_epoch: u64,
    pub config_epoch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum FastPathEffect {
    Send(super::FastPathFrame),
    Propose(super::OriginProposal),
    Deliver(molten_fastpath_core::acceleration::tether::ExtensionDelivery),
    Evidence(Box<Payload>),
    Observed(PathObservation),
}

/// Fast commits and fallbacks of the open view, flushed as evidence when the view closes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Tally {
    first: Option<u64>,
    last: u64,
    fast_committed: u64,
    fallbacks: std::collections::BTreeMap<FallbackClass, u64>,
}

pub struct FastPathReplica<D, B, R> {
    config: FastPathConfig,
    marker_schema_ref: String,
    durability: D,
    buffer: B,
    router: R,
    log: molten_fastpath_core::acceleration::accept::AcceptanceLog,
    term: u64,
    fencing_epoch: u64,
    config_epoch: u64,
    leader_id: Option<String>,
    report: Option<molten_fastpath_core::acceleration::recover::RecoveryReport>,
    known: std::collections::BTreeMap<String, (Operation, Command)>,
    /// Command entries committed since the latest committed recovery marker, bounded one past the
    /// view's acceptance bound: the durable base log recovery extends.
    anchored: Vec<Entry>,
    committed: Ledger,
    delivered: Ledger,
    tracked: usize,
    observed_index: u64,
    gate: Gate,
    lead: Option<leader::lead::Leadership>,
    reachable: std::collections::BTreeSet<String>,
    tally: Tally,
    peak_inflight: u32,
    last_route: Option<molten_fastpath_core::acceleration::helm::RouteDecision>,
    effects: Vec<FastPathEffect>,
    counters: FastPathCounters,
    fault: Option<FastPathFault>,
}

impl<D: AcceptanceDurability, B: ProposalBuffer, R: FastPathRouter> FastPathReplica<D, B, R> {
    /// A node restored from the durable acceptance records of its last view.
    pub fn open(config: FastPathConfig, ports: (D, B, R), origin: FastPathOrigin) -> crate::failures::Result<Self> {
        let (durability, buffer, router) = ports;
        let records: Vec<Persisted> = origin.records.iter().map(|(persisted, _)| persisted.clone()).collect();
        let log = molten_fastpath_core::acceleration::accept::AcceptanceLog::restore(
            accept::scope(&config, origin.view),
            Vec::new(),
            &records,
        )
        .map_err(super::super::failure)?;
        let mut node = Self {
            marker_schema_ref: super::marker_schema_ref()?,
            durability,
            buffer,
            router,
            log,
            term: origin.view,
            fencing_epoch: origin.fencing_epoch,
            config_epoch: origin.config_epoch,
            leader_id: None,
            report: None,
            known: std::collections::BTreeMap::new(),
            anchored: Vec::new(),
            committed: Ledger::new(),
            delivered: Ledger::new(),
            tracked: 0,
            observed_index: origin.observed_index,
            gate: Gate::new(origin.view),
            lead: None,
            reachable: std::iter::once(config.node_id.clone()).collect(),
            tally: Tally::default(),
            peak_inflight: 0,
            last_route: None,
            effects: Vec::new(),
            counters: FastPathCounters::default(),
            fault: None,
            config,
        };
        for (persisted, command) in origin.records {
            let request_ref = super::request_ref(&persisted.record.operation)?;
            node.track(request_ref, persisted.record.operation, command);
        }
        debug_assert_eq!(node.term, origin.view);
        debug_assert!(!node.marker_schema_ref.is_empty());
        Ok(node)
    }

    pub fn config(&self) -> &FastPathConfig {
        &self.config
    }

    pub fn counters(&self) -> FastPathCounters {
        self.counters
    }

    pub fn fault(&self) -> Option<&FastPathFault> {
        self.fault.as_ref()
    }

    pub fn observed_index(&self) -> u64 {
        self.observed_index
    }

    pub fn term(&self) -> u64 {
        self.term
    }

    pub fn acceleration_view(&self) -> u64 {
        self.log.scope().acceleration_view
    }

    /// The whole acceptance order of the current view.
    pub fn accepted(&self) -> Vec<Operation> {
        self.log.accepted()
    }

    pub fn gate(&self) -> &Gate {
        &self.gate
    }

    pub fn durability(&self) -> &D {
        &self.durability
    }

    pub fn is_leading(&self) -> bool {
        self.lead.is_some()
    }

    pub fn is_order_broken(&self) -> bool {
        self.lead.as_ref().is_some_and(leader::lead::Leadership::is_order_broken)
    }

    pub(crate) fn inflight_attempts(&self) -> usize {
        self.lead.as_ref().map_or(0, |lead| lead.attempts.len())
    }

    pub fn peak_inflight(&self) -> u32 {
        self.peak_inflight
    }

    /// The effects produced since the last drain, in the order the service must execute them.
    pub fn drain_effects(&mut self) -> Vec<FastPathEffect> {
        std::mem::take(&mut self.effects)
    }

    /// Base and fast availability over the replicas heard from in this term.
    pub fn availability(&self) -> molten_fastpath_core::acceleration::compose::PathAvailability {
        leader::launch::availability(self)
    }

    /// Admit one client submission. Before the recovery marker commits, work is held, never
    /// proposed; afterwards it takes the next durable acceptance position and enters the buffer.
    pub fn submit(&mut self, operation: Operation, command: Command, fencing_epoch: u64) {
        leader::lead::submit(self, operation, command, fencing_epoch);
    }

    /// What the base replica did with a released proposal: a refusal makes the submission
    /// retryable, and a request the base engine already committed converges as committed.
    pub fn on_proposal_receipt(&mut self, request_ref: &str, receipt: super::ProposalReceipt) {
        leader::settle::on_proposal_receipt(self, request_ref, receipt);
    }

    fn set_fault(&mut self, fault: FastPathFault) {
        if self.fault.is_none() {
            tracing::warn!(target: "molten_fastpath", node = %self.config.node_id, ?fault, "fast path stopped routing");
            self.fault = Some(fault);
        }
    }

    fn count_fallback(&mut self, class: FallbackClass) {
        let count = self.tally.fallbacks.entry(class).or_insert(0);
        *count = count.saturating_add(1);
        self.counters.fallbacks = self.counters.fallbacks.saturating_add(1);
        if class == FallbackClass::Attempt(molten_fastpath_core::quorate::FallbackReason::Conflict) {
            self.counters.conflicts = self.counters.conflicts.saturating_add(1);
        }
    }

    fn frame(&self, to: &str, message: super::FastPathMessage) -> super::FastPathFrame {
        super::FastPathFrame {
            group_binding_ref: self.config.group_binding_ref.clone(),
            from: self.config.node_id.clone(),
            to: to.to_owned(),
            term: self.term,
            fencing_epoch: self.fencing_epoch,
            config_epoch: self.config_epoch,
            message,
        }
    }

    fn send(&mut self, frame: super::FastPathFrame) {
        self.counters.frames_sent = self.counters.frames_sent.saturating_add(1);
        self.effects.push(FastPathEffect::Send(frame));
    }

    fn peers(&self) -> Vec<String> {
        self.config.voters.iter().filter(|voter| **voter != self.config.node_id).cloned().collect()
    }

    /// Track a session operation, refusing past the configured tracking bound.
    fn track(&mut self, request_ref: String, operation: Operation, command: Command) -> bool {
        if self.known.contains_key(&request_ref) {
            return true;
        }
        if self.tracked >= self.config.max_tracked_operations {
            self.set_fault(FastPathFault::TrackingBound);
            return false;
        }
        self.tracked = self.tracked.saturating_add(1);
        self.known.insert(request_ref, (operation, command));
        true
    }
}
