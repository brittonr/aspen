//! Live [`ReplicatedCoordinationBackend`] over replicated [`crate::member::ConsensusNode`] and
//! clearly separated single-process [`LocalOnlyCoordinationBackend`].
// r[impl molten.coordination.replicated_raft_backend]

/// Live replicated Raft coordination backend supporting `ReadMode::Linearizable` (via leader
/// `ReadProbe` quorum barrier) and `ReadMode::LocalStale`, while explicitly denying
/// `ReadMode::Lease` fail-closed.
// r[impl molten.coordination.replicated_raft_backend]
pub struct ReplicatedCoordinationBackend {
    node: crate::member::ConsensusNode,
    state_machine: std::sync::Arc<super::engine::ReplicatedCoordinationStateMachine>,
}

impl std::fmt::Debug for ReplicatedCoordinationBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReplicatedCoordinationBackend")
            .field("execution_mode", &super::types::CoordinationExecutionMode::ReplicatedRaft)
            .field("local_addr", &self.node.local_addr())
            .finish()
    }
}

impl ReplicatedCoordinationBackend {
    /// Start a live replicated Raft coordination replica backed by Iroh QUIC and Redb.
    pub async fn start(
        config: crate::member::ConsensusNodeConfig,
    ) -> Result<Self, super::outcomes::CoordinationBackendError> {
        let state_machine = std::sync::Arc::new(super::engine::ReplicatedCoordinationStateMachine::new());
        let node = crate::member::ConsensusNode::start(
            config,
            std::sync::Arc::clone(&state_machine) as std::sync::Arc<dyn crate::RaftStateMachine>,
        )
        .await?;
        Ok(Self { node, state_machine })
    }

    /// Attach a [`ReplicatedCoordinationBackend`] to an already-started
    /// [`crate::member::ConsensusNode`]
    /// + state machine.
    #[must_use]
    pub fn from_parts(
        node: crate::member::ConsensusNode,
        state_machine: std::sync::Arc<super::engine::ReplicatedCoordinationStateMachine>,
    ) -> Self {
        Self { node, state_machine }
    }

    #[must_use]
    pub const fn execution_mode(&self) -> super::types::CoordinationExecutionMode {
        super::types::CoordinationExecutionMode::ReplicatedRaft
    }

    #[must_use]
    pub fn telemetry(&self) -> crate::member::NodeTelemetry {
        self.node.telemetry()
    }

    #[must_use]
    pub const fn node(&self) -> &crate::member::ConsensusNode {
        &self.node
    }

    /// Propose one deterministic [`super::types::CoordinationCommand`] through Raft consensus and
    /// await quorum commit + local application.
    pub async fn execute(
        &self,
        request_ref: String,
        command: super::types::CoordinationCommand,
        timeout: std::time::Duration,
    ) -> Result<
        (crate::member::CommitOutcome, super::outcomes::CoordinationOutcome),
        super::outcomes::CoordinationBackendError,
    > {
        let payload = serde_json::to_vec(&command)
            .map_err(|err| super::outcomes::CoordinationBackendError::Codec(format!("encode command: {err}")))?;
        let commit = self.node.propose(request_ref, payload, timeout).await?;
        let applied: super::outcomes::AppliedCoordinationResult = serde_json::from_slice(&commit.response)
            .map_err(|err| super::outcomes::CoordinationBackendError::Codec(format!("decode outcome: {err}")))?;
        match applied {
            super::outcomes::AppliedCoordinationResult::Applied(outcome) => Ok((commit, outcome)),
            super::outcomes::AppliedCoordinationResult::Denied(denial) => {
                Err(super::outcomes::CoordinationBackendError::Denied(denial))
            }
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
        mode: molten_raft_core::model::ReadMode,
        timeout: std::time::Duration,
    ) -> Result<super::outcomes::CoordinationReadReceipt, super::outcomes::CoordinationBackendError> {
        if mode == molten_raft_core::model::ReadMode::Lease {
            return Err(super::outcomes::CoordinationBackendError::LeaseReadDenied {
                reason: "ReadMode::Lease is explicitly denied fail-closed without admitted clock/timing assumptions"
                    .to_owned(),
            });
        }
        let barrier = self.node.read_index(request_ref, mode, timeout).await?;
        let snapshot = self.state_machine.snapshot_view().map_err(super::outcomes::CoordinationBackendError::Codec)?;
        Ok(super::outcomes::CoordinationReadReceipt {
            execution_mode: super::types::CoordinationExecutionMode::ReplicatedRaft,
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

#[derive(Debug)]
struct LocalOnlyState {
    machine: super::engine::ReplicatedCoordinationMachine,
    next_index: u64,
}

/// Explicitly separated single-process local-only coordination backend.
///
/// Labeled strictly `LocalOnlySingleProcess`: admits only `LocalCommitted` and `LocalStale`
/// reads, denies `ReadMode::Linearizable` and `ReadMode::Lease` fail-closed, and never silently
/// substitutes for [`ReplicatedCoordinationBackend`].
// r[impl molten.coordination.replicated_raft_backend]
#[derive(Debug)]
pub struct LocalOnlyCoordinationBackend {
    state: std::sync::Mutex<LocalOnlyState>,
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
            state: std::sync::Mutex::new(LocalOnlyState {
                machine: super::engine::ReplicatedCoordinationMachine::new(),
                next_index: 1,
            }),
        }
    }

    #[must_use]
    pub const fn execution_mode(&self) -> super::types::CoordinationExecutionMode {
        super::types::CoordinationExecutionMode::LocalOnlySingleProcess
    }

    pub fn execute(
        &self,
        command: super::types::CoordinationCommand,
    ) -> Result<super::outcomes::CoordinationOutcome, super::outcomes::CoordinationBackendError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| super::outcomes::CoordinationBackendError::Codec("local state lock poisoned".to_owned()))?;
        let log_index = guard.next_index;
        guard.next_index = guard.next_index.saturating_add(1);
        let position = molten_raft_core::model::LogPosition {
            index: log_index,
            term: 1,
        };
        match guard.machine.apply_committed(position, command) {
            super::outcomes::AppliedCoordinationResult::Applied(outcome) => Ok(outcome),
            super::outcomes::AppliedCoordinationResult::Denied(denial) => {
                Err(super::outcomes::CoordinationBackendError::Denied(denial))
            }
        }
    }

    /// Read strictly under single-process local semantics (`local-committed` / `local-stale`).
    pub fn read_local(
        &self,
        mode: super::types::LocalOnlyReadMode,
    ) -> Result<super::outcomes::CoordinationReadReceipt, super::outcomes::CoordinationBackendError> {
        let guard = self
            .state
            .lock()
            .map_err(|_| super::outcomes::CoordinationBackendError::Codec("local state lock poisoned".to_owned()))?;
        let snapshot = guard.machine.snapshot_view();
        Ok(super::outcomes::CoordinationReadReceipt {
            execution_mode: super::types::CoordinationExecutionMode::LocalOnlySingleProcess,
            read_mode: mode.as_str().to_owned(),
            observed_index: snapshot.last_applied_index,
            observed_term: snapshot.last_applied_term,
            snapshot,
        })
    }

    /// Evaluate a consensus [`molten_raft_core::model::ReadMode`] against local-only mode:
    /// explicitly denies `ReadMode::Linearizable` and `ReadMode::Lease` fail-closed.
    pub fn read_with_raft_mode(
        &self,
        mode: molten_raft_core::model::ReadMode,
    ) -> Result<super::outcomes::CoordinationReadReceipt, super::outcomes::CoordinationBackendError> {
        match mode {
            molten_raft_core::model::ReadMode::Linearizable => {
                Err(super::outcomes::CoordinationBackendError::LinearizableDeniedInLocalOnlyMode {
                    reason: "single-process local-only coordination denies ReadMode::Linearizable".to_owned(),
                })
            }
            molten_raft_core::model::ReadMode::Lease => {
                Err(super::outcomes::CoordinationBackendError::LeaseReadDenied {
                    reason: "ReadMode::Lease is denied fail-closed without admitted clock/timing assumptions"
                        .to_owned(),
                })
            }
            molten_raft_core::model::ReadMode::LocalStale => {
                self.read_local(super::types::LocalOnlyReadMode::LocalStale)
            }
        }
    }
}
