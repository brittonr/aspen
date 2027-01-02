//! One simulated replica: its Raft state, its durable fast acceptance store and the acceptance log
//! restored from it, the request pipeline, its application ledger, and its coordinator role.

/// What the durable fast acceptance store holds: the normal view, its installed recovered order,
/// every record persisted in that view, and the view the replica paused for, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct DurableAcceptance {
    pub view: u64,
    pub installed: Vec<molten_fastpath_core::quorate::OperationIdentity>,
    pub records: Vec<molten_fastpath_core::acceleration::accept::PersistedAcceptance>,
    pub paused_view: Option<u64>,
}

impl DurableAcceptance {
    fn initial() -> Self {
        Self {
            view: 0,
            installed: Vec::new(),
            records: Vec::new(),
            paused_view: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct Node {
    pub id: String,
    pub raft: molten_raft_core::model::ReplicaState,
    pub is_up: bool,
    pub is_draining: bool,
    pub incarnation: u64,
    pub inflight_bound: u32,
    pub durable: DurableAcceptance,
    pub log: molten_fastpath_core::acceleration::accept::AcceptanceLog,
    /// Requests waiting for the pipeline, by workload index.
    pub inbox: Vec<usize>,
    /// Staged and waiting for its durable write.
    pub staged: Option<molten_fastpath_core::acceleration::accept::AcceptanceRecord>,
    /// Durable and waiting to be accepted and acknowledged.
    pub persisted: Option<molten_fastpath_core::acceleration::accept::PersistedAcceptance>,
    /// Acknowledged but not yet durable: only under `AcknowledgeBeforePersist`.
    pub unflushed: Vec<molten_fastpath_core::acceleration::accept::PersistedAcceptance>,
    /// The view reported for while still acknowledging in an older one: only under
    /// `ViewStraddledAcknowledgement`.
    pub straddled_view: Option<u64>,
    pub application: molten_fastpath_core::quorate::ApplicationLedger,
    /// Workload indices in application order.
    pub applied: Vec<usize>,
    pub view_leaders: std::collections::BTreeMap<u64, usize>,
    /// Recovery reports for `reports_view`, by reporting replica.
    pub reports: std::collections::BTreeMap<String, molten_fastpath_core::acceleration::recover::RecoveryReport>,
    pub reports_view: u64,
    pub coordinator: Option<super::super::protocol::leader::Coordinator>,
}

impl Node {
    pub(in super::super) fn new(raft: molten_raft_core::model::ReplicaState, inflight_bound: u32) -> Self {
        let id = raft.node_id.clone();
        let durable = DurableAcceptance::initial();
        let log = molten_fastpath_core::acceleration::accept::AcceptanceLog::open(
            scope(&id, durable.view, inflight_bound),
            Vec::new(),
        );
        debug_assert!(!id.is_empty());
        debug_assert!(inflight_bound > 0);
        Self {
            id,
            raft,
            is_up: true,
            is_draining: false,
            incarnation: 1,
            inflight_bound,
            durable,
            log,
            inbox: Vec::new(),
            staged: None,
            persisted: None,
            unflushed: Vec::new(),
            straddled_view: None,
            application: molten_fastpath_core::quorate::ApplicationLedger::new(),
            applied: Vec::new(),
            view_leaders: std::collections::BTreeMap::new(),
            reports: std::collections::BTreeMap::new(),
            reports_view: 0,
            coordinator: None,
        }
    }

    /// Lose every volatile fast-path field, as a crash does.
    pub(in super::super) fn crash(&mut self) {
        self.is_up = false;
        self.inbox.clear();
        self.staged = None;
        self.persisted = None;
        self.unflushed.clear();
        self.straddled_view = None;
        self.view_leaders.clear();
        self.reports.clear();
        self.coordinator = None;
    }

    /// Rebuild the acceptance log from the durable store, paused again if it had paused.
    pub(in super::super) fn restore_log(
        &mut self,
    ) -> Result<(), molten_fastpath_core::acceleration::accept::AcceptanceIssue> {
        let scope = scope(&self.id, self.durable.view, self.inflight_bound);
        let mut log = molten_fastpath_core::acceleration::accept::AcceptanceLog::restore(
            scope,
            self.durable.installed.clone(),
            &self.durable.records,
        )?;
        if let Some(view) = self.durable.paused_view {
            log.pause(view)?;
        }
        self.log = log;
        Ok(())
    }

    /// Whether the acceptance log is paused for a view change.
    pub(in super::super) fn is_paused(&self) -> bool {
        self.durable.paused_view.is_some()
    }
}

/// The acceptance scope of a replica's log in a normal view.
pub(in super::super) fn scope(
    replica_id: &str,
    view: u64,
    inflight_bound: u32,
) -> molten_fastpath_core::acceleration::accept::AcceptanceScope {
    molten_fastpath_core::acceleration::accept::AcceptanceScope {
        replica_id: replica_id.to_owned(),
        acceleration_view: view,
        base_view: view,
        contract: super::super::model::names::classifier_contract(),
        inflight_bound,
    }
}
