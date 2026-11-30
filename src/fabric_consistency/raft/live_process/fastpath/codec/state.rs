//! The state a child publishes after every turn in which it changed: its process, base replica,
//! log, fast-path service, fast-path wire, client replies, and base evidence hashes. The parent
//! waits on these canonical records instead of on time, and asserts on them.

type Counters = crate::fabric_consistency::fastpath::shell::NodeCounters;

pub(super) const STATE_SCHEMA: &str = "molten.fabric-consistency.fastpath-live-node.v1";
pub(super) const STATE_ARITY: usize = 13;
pub(super) const COUNTER_COUNT: usize = 17;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EntryKind {
    /// A leader's election no-op.
    Noop,
    /// A fast-path recovery marker.
    Marker,
    Command,
}

impl EntryKind {
    pub(super) const ALL: [Self; 3] = [Self::Noop, Self::Marker, Self::Command];

    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Noop => "noop",
            Self::Marker => "marker",
            Self::Command => "command",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LogEntry {
    pub(super) index: u64,
    pub(super) term: u64,
    pub(super) kind: EntryKind,
    pub(super) request_ref: String,
    pub(super) is_committed: bool,
}

/// The fast-path service as its status reads; all empty for a child that runs none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ShellState {
    pub(super) is_active: bool,
    /// Why a started service runs no fast path; empty while it runs one or none was started.
    pub(super) inactive: String,
    /// The supervision phase; empty for a child without a service.
    pub(super) supervision: String,
    pub(super) view: u64,
    /// The recovery gate's phase; empty while inactive.
    pub(super) phase: String,
    pub(super) is_leading: bool,
    pub(super) is_every_replica_required: bool,
    pub(super) is_order_broken: bool,
    pub(super) fault: String,
    pub(super) inflight: u64,
    pub(super) counters: Counters,
    /// The request refs of the view's acceptance order.
    pub(super) accepted: Vec<String>,
    /// Whether the fast-acceptance table exists in this node's storage namespace.
    pub(super) has_table: bool,
}

/// The fast-path wire's own counts, which outlive an inactive service that dropped the wire.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct WireCounts {
    pub(super) sent: u64,
    pub(super) received: u64,
    pub(super) failed: u64,
    /// Frames this node dropped on receipt while isolated, or because they named another sender.
    pub(super) dropped: u64,
}

/// One client submission's answer, and whether it came before this node's base log committed the
/// submission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Reply {
    pub(super) request_ref: String,
    pub(super) outcome: String,
    pub(super) is_before_base_commit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct NodeState {
    pub(super) node_id: String,
    pub(super) process_id: u64,
    pub(super) commands_done: u64,
    pub(super) role: crate::fabric_consistency::raft::ReplicaRole,
    pub(super) term: u64,
    pub(super) commit_index: u64,
    /// Whether a restarted replica still recovers its admission from its peers.
    pub(super) is_recovering: bool,
    pub(super) log: Vec<LogEntry>,
    pub(super) shell: ShellState,
    pub(super) wire: WireCounts,
    pub(super) replies: Vec<Reply>,
    /// The canonical hash of the base replica's evidence record refs, in order.
    pub(super) evidence_ref: String,
    /// The base replica's aggregate health evidence ref.
    pub(super) health_ref: String,
}

impl NodeState {
    /// The request refs of the committed commands, in log order; no-ops and markers excluded.
    pub(super) fn commands(&self) -> Vec<String> {
        self.log
            .iter()
            .filter(|entry| entry.is_committed && entry.kind == EntryKind::Command)
            .map(|entry| entry.request_ref.clone())
            .collect()
    }

    /// The committed log index of `request_ref`.
    pub(super) fn index_of(&self, request_ref: &str) -> Option<u64> {
        let committed = self.log.iter().filter(|entry| entry.is_committed);
        committed.filter(|entry| entry.request_ref == request_ref).map(|entry| entry.index).next()
    }

    /// The committed recovery markers, in log order.
    pub(super) fn markers(&self) -> Vec<&LogEntry> {
        self.log.iter().filter(|entry| entry.is_committed && entry.kind == EntryKind::Marker).collect()
    }

    pub(super) fn reply(&self, request_ref: &str) -> Option<&Reply> {
        self.replies.iter().find(|reply| reply.request_ref == request_ref)
    }

    pub(super) fn last_index(&self) -> u64 {
        self.log.last().map_or(0, |entry| entry.index)
    }
}

pub(super) fn state_path(run_directory: &std::path::Path, node_id: &str) -> std::path::PathBuf {
    run_directory.join(format!("{node_id}-fastpath-state.preserves"))
}

fn strings(values: &[String]) -> preserves::IOValue {
    crate::preserves_rail::sequence(values.iter().map(crate::preserves_rail::string).collect())
}

fn numbers(values: &[u64]) -> preserves::IOValue {
    crate::preserves_rail::sequence(values.iter().copied().map(crate::preserves_rail::u64_value).collect())
}

fn counter_values(counters: &Counters) -> [u64; COUNTER_COUNT] {
    [
        counters.accepted,
        counters.acknowledged,
        counters.withheld,
        counters.persist_failures,
        counters.frames_sent,
        counters.frames_received,
        counters.frames_rejected,
        counters.fast_commits,
        counters.original_commits,
        counters.duplicates_suppressed,
        counters.recovered,
        counters.recovered_duplicates,
        counters.order_violations,
        counters.held,
        counters.fallbacks,
        counters.conflicts,
        counters.original_only,
    ]
}

fn shell_value(shell: &ShellState) -> preserves::IOValue {
    crate::preserves_rail::record("shell", vec![
        crate::preserves_rail::bool_value(shell.is_active),
        crate::preserves_rail::string(&shell.inactive),
        crate::preserves_rail::string(&shell.supervision),
        crate::preserves_rail::u64_value(shell.view),
        crate::preserves_rail::string(&shell.phase),
        crate::preserves_rail::bool_value(shell.is_leading),
        crate::preserves_rail::bool_value(shell.is_every_replica_required),
        crate::preserves_rail::bool_value(shell.is_order_broken),
        crate::preserves_rail::string(&shell.fault),
        crate::preserves_rail::u64_value(shell.inflight),
        numbers(&counter_values(&shell.counters)),
        strings(&shell.accepted),
        crate::preserves_rail::bool_value(shell.has_table),
    ])
}

fn entry_value(entry: &LogEntry) -> preserves::IOValue {
    crate::preserves_rail::record("entry", vec![
        crate::preserves_rail::u64_value(entry.index),
        crate::preserves_rail::u64_value(entry.term),
        crate::preserves_rail::string(entry.kind.as_str()),
        crate::preserves_rail::string(&entry.request_ref),
        crate::preserves_rail::bool_value(entry.is_committed),
    ])
}

fn reply_value(reply: &Reply) -> preserves::IOValue {
    crate::preserves_rail::record("reply", vec![
        crate::preserves_rail::string(&reply.request_ref),
        crate::preserves_rail::string(&reply.outcome),
        crate::preserves_rail::bool_value(reply.is_before_base_commit),
    ])
}

pub(super) fn state_value(state: &NodeState) -> preserves::IOValue {
    let wire = [state.wire.sent, state.wire.received, state.wire.failed, state.wire.dropped];
    crate::preserves_rail::record(STATE_SCHEMA, vec![
        crate::preserves_rail::string(&state.node_id),
        crate::preserves_rail::u64_value(state.process_id),
        crate::preserves_rail::u64_value(state.commands_done),
        crate::preserves_rail::string(state.role.as_str()),
        crate::preserves_rail::u64_value(state.term),
        crate::preserves_rail::u64_value(state.commit_index),
        crate::preserves_rail::bool_value(state.is_recovering),
        crate::preserves_rail::sequence(state.log.iter().map(entry_value).collect()),
        shell_value(&state.shell),
        numbers(&wire),
        crate::preserves_rail::sequence(state.replies.iter().map(reply_value).collect()),
        crate::preserves_rail::string(&state.evidence_ref),
        crate::preserves_rail::string(&state.health_ref),
    ])
}
