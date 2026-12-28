//! Live [`ReplicatedCoordinationBackend`] over replicated [`RaftNode`] and clearly separated
//! single-process [`LocalOnlyCoordinationBackend`].
// r[impl molten.coordination.replicated_raft_backend]

use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use molten_raft_core::model::ReadMode;

use super::machine::ReplicatedCoordinationMachine;
use super::machine::ReplicatedCoordinationStateMachine;
use super::outcomes::AppliedCoordinationResult;
use super::outcomes::CoordinationBackendError;
use super::outcomes::CoordinationOutcome;
use super::outcomes::CoordinationReadReceipt;
use super::types::CoordinationCommand;
use super::types::CoordinationExecutionMode;
use super::types::LocalOnlyReadMode;
use crate::node::CommitOutcome;
use crate::node::RaftNode;
use crate::node::RaftNodeConfig;
use crate::node::RaftTelemetry;

/// Live replicated Raft coordination backend supporting `ReadMode::Linearizable` (via leader
/// `ReadProbe` quorum barrier) and `ReadMode::LocalStale`, while explicitly denying
/// `ReadMode::Lease` fail-closed.
// r[impl molten.coordination.replicated_raft_backend]
pub struct ReplicatedCoordinationBackend {
    node: RaftNode,
    state_machine: Arc<ReplicatedCoordinationStateMachine>,
}

impl std::fmt::Debug for ReplicatedCoordinationBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReplicatedCoordinationBackend")
            .field("execution_mode", &CoordinationExecutionMode::ReplicatedRaft)
            .field("local_addr", &self.node.local_addr())
            .finish()
    }
}

impl ReplicatedCoordinationBackend {
    /// Start a live replicated Raft coordination replica backed by Iroh QUIC and Redb.
    pub async fn start(config: RaftNodeConfig) -> Result<Self, CoordinationBackendError> {
        let state_machine = Arc::new(ReplicatedCoordinationStateMachine::new());
        let node = RaftNode::start(config, Arc::clone(&state_machine) as Arc<dyn crate::RaftStateMachine>).await?;
        Ok(Self { node, state_machine })
    }

    /// Attach a [`ReplicatedCoordinationBackend`] to an already-started [`RaftNode`] + state
    /// machine.
    #[must_use]
    pub fn from_parts(node: RaftNode, state_machine: Arc<ReplicatedCoordinationStateMachine>) -> Self {
        Self { node, state_machine }
    }

    #[must_use]
    pub const fn execution_mode(&self) -> CoordinationExecutionMode {
        CoordinationExecutionMode::ReplicatedRaft
    }

    #[must_use]
    pub fn telemetry(&self) -> RaftTelemetry {
        self.node.telemetry()
    }

    #[must_use]
    pub const fn node(&self) -> &RaftNode {
        &self.node
    }

    /// Propose one deterministic [`CoordinationCommand`] through Raft consensus and await quorum
    /// commit + local application.
    pub async fn execute(
        &self,
        request_ref: String,
        command: CoordinationCommand,
        timeout: Duration,
    ) -> Result<(CommitOutcome, CoordinationOutcome), CoordinationBackendError> {
        let payload = serde_json::to_vec(&command)
            .map_err(|err| CoordinationBackendError::Codec(format!("encode command: {err}")))?;
        let commit = self.node.propose(request_ref, payload, timeout).await?;
        let applied: AppliedCoordinationResult = serde_json::from_slice(&commit.response)
            .map_err(|err| CoordinationBackendError::Codec(format!("decode outcome: {err}")))?;
        match applied {
            AppliedCoordinationResult::Applied(outcome) => Ok((commit, outcome)),
            AppliedCoordinationResult::Denied(denial) => Err(CoordinationBackendError::Denied(denial)),
        }
    }

    /// Execute a coordination read using `ReadMode::Linearizable` (leader read-index quorum
    /// barrier) or `ReadMode::LocalStale`.
    ///
    /// Explicitly denies `ReadMode::Lease` fail-closed without inventing clock/timing assumptions.
    // r[impl molten.coordination.replicated_raft_backend]
    pub async fn read(
        &self,
        request_ref: String,
        mode: ReadMode,
        timeout: Duration,
    ) -> Result<CoordinationReadReceipt, CoordinationBackendError> {
        if mode == ReadMode::Lease {
            return Err(CoordinationBackendError::LeaseReadDenied {
                reason: "ReadMode::Lease is explicitly denied fail-closed without admitted clock/timing assumptions"
                    .to_owned(),
            });
        }
        let barrier = self.node.read_index(request_ref, mode, timeout).await?;
        let snapshot = self.state_machine.snapshot_view().map_err(CoordinationBackendError::Codec)?;
        Ok(CoordinationReadReceipt {
            execution_mode: CoordinationExecutionMode::ReplicatedRaft,
            read_mode: barrier.mode,
            observed_index: barrier.observed_index,
            observed_term: barrier.term,
            snapshot,
        })
    }

    pub async fn shutdown(&self) {
        self.node.shutdown().await;
    }
}

/// Explicitly separated single-process local-only coordination backend.
///
/// Labeled strictly `LocalOnlySingleProcess`: admits only `LocalCommitted` and `LocalStale`
/// reads, denies `ReadMode::Linearizable` and `ReadMode::Lease` fail-closed, and never silently
/// substitutes for [`ReplicatedCoordinationBackend`].
// r[impl molten.coordination.replicated_raft_backend]
#[derive(Debug)]
pub struct LocalOnlyCoordinationBackend {
    machine: Mutex<ReplicatedCoordinationMachine>,
    next_index: Mutex<u64>,
}

impl Default for LocalOnlyCoordinationBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalOnlyCoordinationBackend {
    #[must_use]
    pub fn new() -> Self {
        Self {
            machine: Mutex::new(ReplicatedCoordinationMachine::new()),
            next_index: Mutex::new(1),
        }
    }

    #[must_use]
    pub const fn execution_mode(&self) -> CoordinationExecutionMode {
        CoordinationExecutionMode::LocalOnlySingleProcess
    }

    pub fn execute(&self, command: CoordinationCommand) -> Result<CoordinationOutcome, CoordinationBackendError> {
        let mut idx = self
            .next_index
            .lock()
            .map_err(|_| CoordinationBackendError::Codec("local index lock poisoned".to_owned()))?;
        let log_index = *idx;
        *idx = idx.saturating_add(1);
        let mut guard = self
            .machine
            .lock()
            .map_err(|_| CoordinationBackendError::Codec("local machine lock poisoned".to_owned()))?;
        match guard.apply_committed(log_index, 1, command) {
            AppliedCoordinationResult::Applied(outcome) => Ok(outcome),
            AppliedCoordinationResult::Denied(denial) => Err(CoordinationBackendError::Denied(denial)),
        }
    }

    /// Read strictly under single-process local semantics (`local-committed` / `local-stale`).
    pub fn read_local(&self, mode: LocalOnlyReadMode) -> Result<CoordinationReadReceipt, CoordinationBackendError> {
        let guard = self
            .machine
            .lock()
            .map_err(|_| CoordinationBackendError::Codec("local machine lock poisoned".to_owned()))?;
        let snapshot = guard.snapshot_view();
        Ok(CoordinationReadReceipt {
            execution_mode: CoordinationExecutionMode::LocalOnlySingleProcess,
            read_mode: mode.as_str().to_owned(),
            observed_index: snapshot.last_applied_index,
            observed_term: snapshot.last_applied_term,
            snapshot,
        })
    }

    /// Evaluate a consensus [`ReadMode`] against local-only mode: explicitly denies
    /// `ReadMode::Linearizable` and `ReadMode::Lease` fail-closed.
    pub fn read_with_raft_mode(&self, mode: ReadMode) -> Result<CoordinationReadReceipt, CoordinationBackendError> {
        match mode {
            ReadMode::Linearizable => Err(CoordinationBackendError::LinearizableDeniedInLocalOnlyMode {
                reason: "single-process local-only coordination denies ReadMode::Linearizable".to_owned(),
            }),
            ReadMode::Lease => Err(CoordinationBackendError::LeaseReadDenied {
                reason: "ReadMode::Lease is denied fail-closed without admitted clock/timing assumptions".to_owned(),
            }),
            ReadMode::LocalStale => self.read_local(LocalOnlyReadMode::LocalStale),
        }
    }
}
