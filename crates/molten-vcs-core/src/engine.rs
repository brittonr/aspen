//! Proof-carrying Multi-Raft VCS state machine for refs, Jujutsu op-logs, Radicle COBs, and
//! copy-on-write virtual agent workspaces.
//!
//! Pure `#![no_std]` (`core` + `alloc`) deterministic state machine: zero filesystem I/O, zero
//! ambient clocks, zero ambient randomness, and atomic fail-closed transitions (no partial
//! mutation on error).

mod commands;
mod fault;
mod mutations;
mod queries;
mod records;
mod snapshot;
mod workspace;

pub use commands::ApplyOutcome;
pub use commands::ApplyReceipt;
pub use commands::RepositoryCommand;
pub use fault::StateError;
pub use records::CobRecord;
pub use records::JjOpLogState;
pub use records::JjOperation;
pub use records::MissingObjectsDelta;
pub use records::OverlayDelta;
pub use records::ProofCarryingMergeBundle;
pub use records::ProtectedBranchPolicy;
pub use records::RefRecord;
pub use records::VirtualWorkspaceLease;

/// Current snapshot schema version embedded in canonical Preserves envelopes.
pub const VCS_SNAPSHOT_SCHEMA_VERSION: u64 = 1;
/// Maximum ancestor traversal steps during fast-forward checks.
pub const MAX_ANCESTRY_WALK_STEPS: usize = 100_000;
/// Maximum COB JSON payload size in bytes (1 MiB).
pub const MAX_COB_PAYLOAD_BYTES: usize = 1_048_576;

/// Deterministic Multi-Raft VCS state machine.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct RepositoryStateMachine {
    pub last_applied_index: u64,
    pub last_applied_term: u64,
    pub policy: ProtectedBranchPolicy,
    /// Map of `(repo, ref_name)` -> [`RefRecord`].
    pub refs: alloc::collections::BTreeMap<(alloc::string::String, alloc::string::String), RefRecord>,
    /// Commit parent DAG for fast-forward ancestry checks (`commit_digest` -> `parents`).
    pub commit_parents:
        alloc::collections::BTreeMap<crate::model::ContentDigest, alloc::vec::Vec<crate::model::ContentDigest>>,
    /// Map of `commit_digest` -> `tree_digest` for known commits.
    pub commit_trees: alloc::collections::BTreeMap<crate::model::ContentDigest, crate::model::ContentDigest>,
    /// Per-repository Jujutsu operation DAG and conflict-free head set.
    pub jj_ops: alloc::collections::BTreeMap<alloc::string::String, JjOpLogState>,
    /// Map of `(repo, cob_type, object_id)` -> [`CobRecord`].
    pub cobs:
        alloc::collections::BTreeMap<(alloc::string::String, alloc::string::String, alloc::string::String), CobRecord>,
    /// Monotonic fence token counter for virtual workspaces.
    pub next_fence_token: u64,
    /// Map of `workspace_id` -> [`VirtualWorkspaceLease`].
    pub workspaces: alloc::collections::BTreeMap<alloc::string::String, VirtualWorkspaceLease>,
    /// Registered content-addressed object digests (blobs, trees, commits) for set reconciliation.
    pub known_objects: alloc::collections::BTreeSet<crate::model::ContentDigest>,
}

impl Default for RepositoryStateMachine {
    fn default() -> Self {
        Self::new(ProtectedBranchPolicy::default())
    }
}

impl RepositoryStateMachine {
    /// Creates an empty [`RepositoryStateMachine`] with the specified [`ProtectedBranchPolicy`].
    #[must_use]
    pub fn new(policy: ProtectedBranchPolicy) -> Self {
        Self {
            last_applied_index: 0,
            last_applied_term: 0,
            policy,
            refs: alloc::collections::BTreeMap::new(),
            commit_parents: alloc::collections::BTreeMap::new(),
            commit_trees: alloc::collections::BTreeMap::new(),
            jj_ops: alloc::collections::BTreeMap::new(),
            cobs: alloc::collections::BTreeMap::new(),
            next_fence_token: 0,
            workspaces: alloc::collections::BTreeMap::new(),
            known_objects: alloc::collections::BTreeSet::new(),
        }
    }

    /// Applies one committed Raft log entry atomically.
    ///
    /// On error, the state machine is guaranteed to remain unmodified.
    pub fn apply_committed(
        &mut self,
        log_index: u64,
        term: u64,
        cmd: RepositoryCommand,
    ) -> Result<ApplyReceipt, StateError> {
        if log_index == 0 || log_index <= self.last_applied_index {
            return Err(StateError::StaleLogIndex {
                last_applied: self.last_applied_index,
                incoming: log_index,
            });
        }
        if term < self.last_applied_term {
            return Err(StateError::StaleTerm {
                last_term: self.last_applied_term,
                incoming: term,
            });
        }

        let outcome = match cmd {
            RepositoryCommand::AcquireWorkspaceLease { .. }
            | RepositoryCommand::FlushWorkspaceOverlay { .. }
            | RepositoryCommand::ReleaseWorkspaceLease { .. }
            | RepositoryCommand::ExpireWorkspaceLeases { .. } => self.apply_workspace_command(log_index, term, cmd)?,
            RepositoryCommand::AppendJjOp { .. } | RepositoryCommand::UpsertCob { .. } => {
                self.apply_collab_command(log_index, term, cmd)?
            }
            other => self.apply_ref_or_policy_command(log_index, term, other)?,
        };

        self.last_applied_index = log_index;
        self.last_applied_term = term;
        let state_digest = self.state_digest();
        Ok(ApplyReceipt {
            log_index,
            term,
            state_digest,
            outcome,
        })
    }

    fn apply_ref_or_policy_command(
        &mut self,
        log_index: u64,
        term: u64,
        cmd: RepositoryCommand,
    ) -> Result<ApplyOutcome, StateError> {
        match cmd {
            RepositoryCommand::RegisterCommit { commit } => self.apply_register_commit(commit),
            RepositoryCommand::RegisterObjects { digests } => Ok(self.apply_register_objects(digests)),
            RepositoryCommand::SetPolicy { policy } => {
                self.policy = policy;
                Ok(ApplyOutcome::PolicyUpdated)
            }
            RepositoryCommand::RevokeUcanGrant { grant_digest } => {
                self.policy.revoked_ucan_grants.insert(grant_digest.clone());
                Ok(ApplyOutcome::UcanGrantRevoked { grant_digest })
            }
            RepositoryCommand::BootstrapImportRef {
                repo,
                ref_name,
                commit_digest,
                git_oid,
            } => self.apply_bootstrap_import_ref(log_index, term, mutations::refs::BootstrapImportInput {
                repo,
                ref_name,
                commit_digest,
                git_oid,
            }),
            RepositoryCommand::AdvanceRef {
                repo,
                ref_name,
                expected_old,
                new_commit,
                proof_bundle,
                allow_force,
                touched_paths,
            } => self.apply_advance_ref(log_index, term, mutations::refs::RefAdvanceInput {
                repo,
                ref_name,
                expected_old,
                new_commit,
                proof_bundle,
                is_force_allowed: allow_force,
                touched_paths,
            }),
            other => self.apply_collab_command(log_index, term, other),
        }
    }

    fn apply_collab_command(
        &mut self,
        log_index: u64,
        term: u64,
        cmd: RepositoryCommand,
    ) -> Result<ApplyOutcome, StateError> {
        match cmd {
            RepositoryCommand::AppendJjOp {
                repo,
                op_id,
                parent_ops,
                view_digest,
                working_copy_commit,
                origin_node,
            } => self.apply_append_jj_op(log_index, term, mutations::collab::JjOpAppendInput {
                repo,
                op_id,
                parent_ops,
                view_digest,
                working_copy_commit,
                origin_node,
            }),
            RepositoryCommand::UpsertCob {
                repo,
                cob_type,
                object_id,
                actor_id,
                expected_epoch,
                payload_digest,
                payload_json,
            } => self.apply_upsert_cob(log_index, term, mutations::collab::CobUpsertInput {
                repo,
                cob_type,
                object_id,
                actor_id,
                expected_epoch,
                payload_digest,
                payload_json,
            }),
            other => self.apply_workspace_command(log_index, term, other),
        }
    }

    fn apply_workspace_command(
        &mut self,
        log_index: u64,
        term: u64,
        cmd: RepositoryCommand,
    ) -> Result<ApplyOutcome, StateError> {
        match cmd {
            RepositoryCommand::AcquireWorkspaceLease {
                workspace_id,
                repo,
                base_ref,
                base_commit,
                agent_id,
                now_tick,
                lease_ttl_ticks,
            } => self.apply_acquire_workspace_lease(workspace::LeaseAcquireInput {
                workspace_id,
                repo,
                base_ref,
                base_commit,
                agent_id,
                now_tick,
                lease_ttl_ticks,
            }),
            RepositoryCommand::FlushWorkspaceOverlay {
                workspace_id,
                agent_id,
                fence_token,
                now_tick,
                delta,
                new_commit,
            } => self.apply_flush_workspace_overlay(workspace::OverlayFlushInput {
                workspace_id,
                agent_id,
                fence_token,
                now_tick,
                delta,
                new_commit,
            }),
            RepositoryCommand::ReleaseWorkspaceLease {
                workspace_id,
                agent_id,
                fence_token,
            } => self.apply_release_workspace_lease(workspace_id, agent_id, fence_token),
            RepositoryCommand::ExpireWorkspaceLeases { now_tick } => Ok(self.apply_expire_workspace_leases(now_tick)),
            other => self.apply_ref_or_policy_command(log_index, term, other),
        }
    }
}
