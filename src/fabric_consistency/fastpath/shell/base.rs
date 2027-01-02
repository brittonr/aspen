//! The base Raft replica as the fast-path shell sees it, and the command-sequence projection of its
//! log.
//!
//! The acceleration view is the Raft term: a new term is a base view change, and the leader of the
//! term is the one active proposer. Fast positions count commands only, so the projection drops the
//! leader's election no-op and every recovery marker, which occupy Raft log indexes but no command
//! position.

type State = crate::fabric_consistency::raft::ReplicaState;
type Entry = crate::fabric_consistency::raft::ReplicatedEntry;

pub type OriginProposeFuture<'a> = std::pin::Pin<Box<dyn Future<Output = ProposalReceipt> + 'a>>;

/// One original-path proposal the shell feeds the base replica.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginProposal {
    pub request_ref: String,
    pub command_ref: String,
    pub command_schema_ref: String,
}

/// What the base replica did with a proposal, read back from its state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum ProposalReceipt {
    /// The leader appended the proposal to its log.
    Appended,
    /// The request already committed inside the base engine's duplicate window.
    AlreadyCommitted,
    /// The replica refused it: not the leader, not a voter, stopped, or at its log bound.
    Rejected,
}

/// The base replica a fast-path shell rides beside. The shell reads its state and feeds it
/// `Propose` events; it never changes a base transition.
pub trait BaseReplica {
    fn base_state(&self) -> &State;

    fn propose_base<'a>(&'a mut self, proposal: &'a OriginProposal) -> OriginProposeFuture<'a>;
}

/// The receipt of `request_ref` as the replica's state shows it after the proposal.
pub fn proposal_receipt(state: &State, request_ref: &str) -> ProposalReceipt {
    if state.log.iter().any(|entry| entry.request_ref == request_ref) {
        return ProposalReceipt::Appended;
    }
    if state.completed_requests.contains_key(request_ref) {
        return ProposalReceipt::AlreadyCommitted;
    }
    ProposalReceipt::Rejected
}

impl<P: crate::fabric_consistency::raft::BoundLiveReplicaEffectPorts> BaseReplica
    for crate::fabric_consistency::raft::ScopedLiveReplica<P>
{
    fn base_state(&self) -> &State {
        self.state()
    }

    fn propose_base<'a>(&'a mut self, proposal: &'a OriginProposal) -> OriginProposeFuture<'a> {
        Box::pin(async move {
            let _outcome = self
                .handle_event(crate::fabric_consistency::raft::ReplicaEvent::Propose {
                    request_ref: proposal.request_ref.clone(),
                    command_ref: proposal.command_ref.clone(),
                    command_schema_ref: proposal.command_schema_ref.clone(),
                })
                .await;
            proposal_receipt(self.state(), &proposal.request_ref)
        })
    }
}

/// One observation of the base replica: its term and leadership, epochs, and the committed log
/// entries the shell has not yet observed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OriginView {
    pub node_id: String,
    pub term: u64,
    pub is_leader: bool,
    pub leader_id: Option<String>,
    pub fencing_epoch: u64,
    pub config_epoch: u64,
    /// Whether an entry of the current term has committed: a new leader's no-op commits every
    /// earlier entry, so the leader's committed log is then the durable base log.
    pub is_term_committed: bool,
    /// Committed entries after the observed index, in index order.
    pub committed: Vec<Entry>,
    /// Whether committed entries after the observed index were compacted before the shell saw them.
    pub is_gap: bool,
}

/// Observe `state` after the shell's last observed log index.
pub fn observe_origin(state: &State, observed_index: u64) -> OriginView {
    let committed: Vec<Entry> = state
        .log
        .iter()
        .filter(|entry| entry.index > observed_index && entry.index <= state.commit_index)
        .cloned()
        .collect();
    let is_gap = state.commit_index > observed_index
        && committed.first().is_none_or(|entry| entry.index != observed_index.saturating_add(1));
    debug_assert!(!state.node_id.is_empty());
    debug_assert!(committed.iter().all(|entry| entry.index > observed_index));
    OriginView {
        node_id: state.node_id.clone(),
        term: state.current_term,
        is_leader: state.role == crate::fabric_consistency::raft::ReplicaRole::Leader,
        leader_id: state.leader_id.clone(),
        fencing_epoch: state.profile.fencing_epoch,
        config_epoch: state.membership.config_epoch,
        is_term_committed: state
            .log
            .iter()
            .any(|entry| entry.term == state.current_term && entry.index <= state.commit_index),
        committed,
        is_gap,
    }
}

/// The schema ref every recovery marker entry carries; no client command may use it.
pub fn marker_schema_ref() -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("fastpath-recovery-marker-schema-v1", vec![]))
}

/// The base proposal of a recovery marker: command and request refs derived from its reference.
pub fn marker_proposal(
    marker: &molten_fastpath_core::acceleration::recover::RecoveryMarker,
    term: u64,
) -> crate::failures::Result<OriginProposal> {
    let reference = crate::codec::string(marker.reference());
    Ok(OriginProposal {
        request_ref: crate::codec::canonical_hash(&crate::codec::record("fastpath-recovery-marker-request-v1", vec![
            reference.clone(),
            crate::codec::u64_value(term),
        ]))?,
        command_ref: crate::codec::canonical_hash(&crate::codec::record("fastpath-recovery-marker-v1", vec![
            reference,
        ]))?,
        command_schema_ref: marker_schema_ref()?,
    })
}

/// Whether `entry` occupies a command position: neither the leader's election no-op nor a marker.
pub fn is_command_entry(entry: &Entry, marker_schema_ref: &str) -> bool {
    !entry.is_leader_noop() && entry.command_schema_ref != marker_schema_ref
}
