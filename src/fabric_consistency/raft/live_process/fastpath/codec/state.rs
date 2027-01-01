//! The state a child publishes after every turn in which it changed: its process, base replica,
//! log, fast-path service, fast-path wire, client replies, and base evidence hashes. The parent
//! waits on these canonical records instead of on time, and asserts on them.

type Counters = crate::fabric_consistency::fastpath::shell::NodeCounters;

pub(in super::super) const STATE_SCHEMA: &str = "molten.fabric-consistency.fastpath-live-node.v1";
pub(in super::super) const STATE_ARITY: usize = 13;
pub(in super::super) const COUNTER_COUNT: usize = 17;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub(in super::super) enum EntryKind {
    /// A leader's election no-op.
    Noop,
    /// A fast-path recovery marker.
    Marker,
    Command,
}

impl EntryKind {
    pub(in super::super) const ALL: [Self; 3] = [Self::Noop, Self::Marker, Self::Command];

    pub(in super::super) fn as_str(self) -> &'static str {
        match self {
            Self::Noop => "noop",
            Self::Marker => "marker",
            Self::Command => "command",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct LogEntry {
    pub(in super::super) index: u64,
    pub(in super::super) term: u64,
    pub(in super::super) kind: EntryKind,
    pub(in super::super) request_ref: String,
    pub(in super::super) is_committed: bool,
}

/// The fast-path service as its status reads; all empty for a child that runs none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(in super::super) struct ShellState {
    pub(in super::super) is_active: bool,
    /// Why a started service runs no fast path; empty while it runs one or none was started.
    pub(in super::super) inactive: String,
    /// The supervision phase; empty for a child without a service.
    pub(in super::super) supervision: String,
    pub(in super::super) view: u64,
    /// The recovery gate's phase; empty while inactive.
    pub(in super::super) phase: String,
    pub(in super::super) is_leading: bool,
    pub(in super::super) is_every_replica_required: bool,
    pub(in super::super) is_order_broken: bool,
    pub(in super::super) fault: String,
    pub(in super::super) inflight: u64,
    pub(in super::super) counters: Counters,
    /// The request refs of the view's acceptance order.
    pub(in super::super) accepted: Vec<String>,
    /// Whether the fast-acceptance table exists in this node's storage namespace.
    pub(in super::super) has_table: bool,
}

/// The fast-path wire's own counts, which outlive an inactive service that dropped the wire.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(in super::super) struct WireCounts {
    pub(in super::super) sent: u64,
    pub(in super::super) received: u64,
    pub(in super::super) failed: u64,
    /// Frames this node dropped on receipt while isolated, or because they named another sender.
    pub(in super::super) dropped: u64,
}

/// One client submission's answer, and whether it came before this node's base log committed the
/// submission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct Reply {
    pub(in super::super) request_ref: String,
    pub(in super::super) outcome: String,
    pub(in super::super) is_before_base_commit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct NodeState {
    pub(in super::super) node_id: String,
    pub(in super::super) process_id: u64,
    pub(in super::super) commands_done: u64,
    pub(in super::super) role: crate::fabric_consistency::raft::ReplicaRole,
    pub(in super::super) term: u64,
    pub(in super::super) commit_index: u64,
    /// Whether a restarted replica still recovers its admission from its peers.
    pub(in super::super) is_recovering: bool,
    pub(in super::super) log: Vec<LogEntry>,
    pub(in super::super) shell: ShellState,
    pub(in super::super) wire: WireCounts,
    pub(in super::super) replies: Vec<Reply>,
    /// The canonical hash of the base replica's evidence record refs, in order.
    pub(in super::super) evidence_ref: String,
    /// The base replica's aggregate health evidence ref.
    pub(in super::super) health_ref: String,
}

impl NodeState {
    /// The request refs of the committed commands, in log order; no-ops and markers excluded.
    pub(in super::super) fn commands(&self) -> Vec<String> {
        self.log
            .iter()
            .filter(|entry| entry.is_committed && entry.kind == EntryKind::Command)
            .map(|entry| entry.request_ref.clone())
            .collect()
    }

    /// The committed log index of `request_ref`.
    pub(in super::super) fn index_of(&self, request_ref: &str) -> Option<u64> {
        let committed = self.log.iter().filter(|entry| entry.is_committed);
        committed.filter(|entry| entry.request_ref == request_ref).map(|entry| entry.index).next()
    }

    /// The committed recovery markers, in log order.
    pub(in super::super) fn markers(&self) -> Vec<&LogEntry> {
        self.log.iter().filter(|entry| entry.is_committed && entry.kind == EntryKind::Marker).collect()
    }

    pub(in super::super) fn reply(&self, request_ref: &str) -> Option<&Reply> {
        self.replies.iter().find(|reply| reply.request_ref == request_ref)
    }

    pub(in super::super) fn last_index(&self) -> u64 {
        self.log.last().map_or(0, |entry| entry.index)
    }
}

pub(in super::super) fn state_path(run_directory: &std::path::Path, node_id: &str) -> std::path::PathBuf {
    run_directory.join(format!("{node_id}-fastpath-state.preserves"))
}

fn strings(values: &[String]) -> preserves::IOValue {
    crate::codec::sequence(values.iter().map(crate::codec::string).collect())
}

fn numbers(values: &[u64]) -> preserves::IOValue {
    crate::codec::sequence(values.iter().copied().map(crate::codec::u64_value).collect())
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
    crate::codec::record("shell", vec![
        crate::codec::bool_value(crate::codec::BooleanAtom::from(shell.is_active)),
        crate::codec::string(&shell.inactive),
        crate::codec::string(&shell.supervision),
        crate::codec::u64_value(shell.view),
        crate::codec::string(&shell.phase),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(shell.is_leading)),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(shell.is_every_replica_required)),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(shell.is_order_broken)),
        crate::codec::string(&shell.fault),
        crate::codec::u64_value(shell.inflight),
        numbers(&counter_values(&shell.counters)),
        strings(&shell.accepted),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(shell.has_table)),
    ])
}

fn entry_value(entry: &LogEntry) -> preserves::IOValue {
    crate::codec::record("entry", vec![
        crate::codec::u64_value(entry.index),
        crate::codec::u64_value(entry.term),
        crate::codec::string(entry.kind.as_str()),
        crate::codec::string(&entry.request_ref),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(entry.is_committed)),
    ])
}

fn reply_value(reply: &Reply) -> preserves::IOValue {
    crate::codec::record("reply", vec![
        crate::codec::string(&reply.request_ref),
        crate::codec::string(&reply.outcome),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(reply.is_before_base_commit)),
    ])
}

pub(in super::super) fn state_value(state: &NodeState) -> preserves::IOValue {
    let wire = [state.wire.sent, state.wire.received, state.wire.failed, state.wire.dropped];
    crate::codec::record(STATE_SCHEMA, vec![
        crate::codec::string(&state.node_id),
        crate::codec::u64_value(state.process_id),
        crate::codec::u64_value(state.commands_done),
        crate::codec::string(state.role.as_str()),
        crate::codec::u64_value(state.term),
        crate::codec::u64_value(state.commit_index),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(state.is_recovering)),
        crate::codec::sequence(state.log.iter().map(entry_value).collect()),
        shell_value(&state.shell),
        numbers(&wire),
        crate::codec::sequence(state.replies.iter().map(reply_value).collect()),
        crate::codec::string(&state.evidence_ref),
        crate::codec::string(&state.health_ref),
    ])
}
