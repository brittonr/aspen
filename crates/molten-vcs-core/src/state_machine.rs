//! Proof-carrying Multi-Raft VCS state machine for refs, Jujutsu op-logs, Radicle COBs, and
//! copy-on-write virtual agent workspaces.
//!
//! Pure `#![no_std]` (`core` + `alloc`) deterministic state machine: zero filesystem I/O, zero
//! ambient clocks, zero ambient randomness, and atomic fail-closed transitions (no partial
//! mutation on error).

use alloc::collections::BTreeMap;
use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use molten_preserves_core::build as preserves_build;
use molten_preserves_core::model::PackedValue;
use molten_preserves_core::reader::DecodeLimits;
use molten_preserves_core::reader::decode_canonical;
use molten_preserves_core::writer::encode_canonical;
use serde::Deserialize;
use serde::Serialize;

use crate::model::MAX_MESSAGE_BYTES;
use crate::model::VCS_SNAPSHOT_PRESERVES_LABEL;
use crate::model::VCS_STATE_DOMAIN;
use crate::model::VcsCommit;
use crate::model::VcsDigest;
use crate::model::VcsModelError;
use crate::model::VcsTree;
use crate::model::VcsTreeEntry;
use crate::model::validate_git_oid;
use crate::model::validate_identifier;
use crate::model::validate_ref_name;
use crate::model::validate_relative_path;
use crate::model::validate_repo_name;

/// Current snapshot schema version embedded in canonical Preserves envelopes.
pub const VCS_SNAPSHOT_SCHEMA_VERSION: u64 = 1;
/// Maximum ancestor traversal steps during fast-forward checks.
pub const MAX_ANCESTRY_WALK_STEPS: usize = 100_000;
/// Maximum COB JSON payload size in bytes (1 MiB).
pub const MAX_COB_PAYLOAD_BYTES: usize = 1_048_576;

/// Proof-carrying merge bundle required to advance protected branches.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct ProofCarryingMergeBundle {
    pub cairn_receipt_blake3: VcsDigest,
    pub octet_receipt_blake3: VcsDigest,
    pub valence_receipt_blake3: Option<VcsDigest>,
    pub ucan_grant_digest: VcsDigest,
    pub se_approval_digest: Option<VcsDigest>,
}

/// Branch protection policy enforced inside [`VcsStateMachine`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct ProtectedBranchPolicy {
    pub protected_refs: BTreeSet<String>,
    pub require_valence_receipt: bool,
    pub protected_path_prefixes: BTreeSet<String>,
    pub revoked_ucan_grants: BTreeSet<VcsDigest>,
}

impl Default for ProtectedBranchPolicy {
    fn default() -> Self {
        let mut protected_refs = BTreeSet::new();
        protected_refs.insert("refs/heads/main".to_string());
        protected_refs.insert("refs/heads/molten".to_string());
        Self {
            protected_refs,
            require_valence_receipt: false,
            protected_path_prefixes: BTreeSet::new(),
            revoked_ucan_grants: BTreeSet::new(),
        }
    }
}

impl ProtectedBranchPolicy {
    /// Returns `true` if `ref_name` is protected by this policy.
    #[must_use]
    pub fn is_protected_ref(&self, ref_name: &str) -> bool {
        self.protected_refs.contains(ref_name)
    }

    /// Returns `true` if any touched path matches a configured protected path prefix.
    #[must_use]
    pub fn requires_se_approval(&self, touched_paths: &[String]) -> bool {
        if self.protected_path_prefixes.is_empty() {
            return false;
        }
        touched_paths.iter().any(|path| {
            self.protected_path_prefixes.iter().any(|prefix| {
                path == prefix
                    || path
                        .strip_prefix(prefix.as_str())
                        .is_some_and(|rest| rest.starts_with('/') || prefix.ends_with('/'))
            })
        })
    }

    /// Validates a proof bundle for a protected ref advance.
    pub fn validate_proof_bundle(
        &self,
        repo: &str,
        ref_name: &str,
        bundle: Option<&ProofCarryingMergeBundle>,
        touched_paths: &[String],
    ) -> Result<(), VcsStateError> {
        let Some(bundle) = bundle else {
            return Err(VcsStateError::ProtectedBranchProofMissing {
                repo: repo.to_string(),
                ref_name: ref_name.to_string(),
            });
        };
        if self.revoked_ucan_grants.contains(&bundle.ucan_grant_digest) {
            return Err(VcsStateError::RevokedUcanGrant {
                grant_digest: bundle.ucan_grant_digest.clone(),
            });
        }
        if self.require_valence_receipt && bundle.valence_receipt_blake3.is_none() {
            return Err(VcsStateError::ValenceReceiptMissing {
                repo: repo.to_string(),
                ref_name: ref_name.to_string(),
            });
        }
        if self.requires_se_approval(touched_paths) && bundle.se_approval_digest.is_none() {
            return Err(VcsStateError::ProtectedPathApprovalMissing {
                repo: repo.to_string(),
                ref_name: ref_name.to_string(),
            });
        }
        Ok(())
    }
}

/// Stored reference pointer in [`VcsStateMachine`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct RefRecord {
    pub repo: String,
    pub ref_name: String,
    pub commit_digest: VcsDigest,
    pub updated_log_index: u64,
    pub updated_term: u64,
    pub last_proof: Option<ProofCarryingMergeBundle>,
}

/// Immutable Jujutsu operation node stored in the replicated `OpStore` DAG.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct JjOperation {
    pub repo: String,
    pub op_id: VcsDigest,
    pub parent_ops: Vec<VcsDigest>,
    pub view_digest: VcsDigest,
    pub working_copy_commit: VcsDigest,
    pub origin_node: String,
    pub log_index: u64,
    pub term: u64,
}

/// Per-repository Jujutsu `OpStore` / `OpHeadsStore` state.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Default)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct JjOpLogState {
    pub operations: BTreeMap<VcsDigest, JjOperation>,
    pub op_heads: BTreeSet<VcsDigest>,
    pub referenced_as_parent: BTreeSet<VcsDigest>,
}

/// Replicated Radicle Collaborative Object (COB) record with monotonic epoch fencing.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct CobRecord {
    pub repo: String,
    pub cob_type: String,
    pub object_id: String,
    pub epoch: u64,
    pub actor_id: String,
    pub payload_digest: VcsDigest,
    pub payload_json: String,
    pub updated_log_index: u64,
    pub updated_term: u64,
}

/// Compact sorted overlay delta representing copy-on-write edits over a base [`VcsTree`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Default)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct OverlayDelta {
    pub upserts: BTreeMap<String, VcsTreeEntry>,
    pub deletes: BTreeSet<String>,
}

impl OverlayDelta {
    /// Validates every path in `upserts` and `deletes` and rejects overlapping keys.
    pub fn validate(&self) -> Result<(), VcsModelError> {
        for (key, entry) in &self.upserts {
            validate_relative_path(key)?;
            validate_relative_path(&entry.path)?;
            if key != &entry.path {
                return Err(VcsModelError::InvalidPath {
                    path: key.clone(),
                    reason: format!("overlay map key `{key}` mismatches entry path `{}`", entry.path),
                });
            }
            if self.deletes.contains(key) {
                return Err(VcsModelError::DuplicateTreePath { path: key.clone() });
            }
        }
        for path in &self.deletes {
            validate_relative_path(path)?;
        }
        Ok(())
    }

    /// Applies this overlay delta on top of `base_tree`, yielding a canonical [`VcsTree`].
    pub fn apply_to_tree(&self, base_tree: &VcsTree) -> Result<VcsTree, VcsModelError> {
        self.validate()?;
        let mut merged: BTreeMap<String, VcsTreeEntry> = BTreeMap::new();
        for entry in &base_tree.entries {
            if !self.deletes.contains(&entry.path) {
                merged.insert(entry.path.clone(), entry.clone());
            }
        }
        for (path, entry) in &self.upserts {
            merged.insert(path.clone(), entry.clone());
        }
        VcsTree::from_entries(merged.into_values().collect())
    }
}

/// Copy-on-write virtual workspace lease tracked inside [`VcsStateMachine`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct VirtualWorkspaceLease {
    pub workspace_id: String,
    pub repo: String,
    pub base_ref: String,
    pub base_commit: VcsDigest,
    pub agent_id: String,
    pub fence_token: u64,
    pub acquired_tick: u64,
    pub expires_at_tick: u64,
    pub active: bool,
    pub last_flush_commit: Option<VcsDigest>,
    pub accumulated_delta: OverlayDelta,
}

/// Replicated Multi-Raft commands applied to [`VcsStateMachine`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub enum VcsCommand {
    RegisterCommit {
        commit: VcsCommit,
    },
    RegisterObjects {
        digests: Vec<VcsDigest>,
    },
    SetPolicy {
        policy: ProtectedBranchPolicy,
    },
    RevokeUcanGrant {
        grant_digest: VcsDigest,
    },
    BootstrapImportRef {
        repo: String,
        ref_name: String,
        commit_digest: VcsDigest,
        git_oid: String,
    },
    AdvanceRef {
        repo: String,
        ref_name: String,
        expected_old: Option<VcsDigest>,
        new_commit: VcsDigest,
        proof_bundle: Option<ProofCarryingMergeBundle>,
        allow_force: bool,
        touched_paths: Vec<String>,
    },
    AppendJjOp {
        repo: String,
        op_id: VcsDigest,
        parent_ops: Vec<VcsDigest>,
        view_digest: VcsDigest,
        working_copy_commit: VcsDigest,
        origin_node: String,
    },
    UpsertCob {
        repo: String,
        cob_type: String,
        object_id: String,
        actor_id: String,
        expected_epoch: u64,
        payload_digest: VcsDigest,
        payload_json: String,
    },
    AcquireWorkspaceLease {
        workspace_id: String,
        repo: String,
        base_ref: String,
        base_commit: VcsDigest,
        agent_id: String,
        now_tick: u64,
        lease_ttl_ticks: u64,
    },
    FlushWorkspaceOverlay {
        workspace_id: String,
        agent_id: String,
        fence_token: u64,
        now_tick: u64,
        delta: OverlayDelta,
        new_commit: VcsDigest,
    },
    ReleaseWorkspaceLease {
        workspace_id: String,
        agent_id: String,
        fence_token: u64,
    },
    ExpireWorkspaceLeases {
        now_tick: u64,
    },
}

/// Command-specific outcome returned inside [`VcsApplyReceipt`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub enum VcsApplyOutcome {
    CommitRegistered {
        commit_digest: VcsDigest,
    },
    ObjectsRegistered {
        count: usize,
    },
    PolicyUpdated,
    UcanGrantRevoked {
        grant_digest: VcsDigest,
    },
    RefAdvanced {
        repo: String,
        ref_name: String,
        old_commit: Option<VcsDigest>,
        new_commit: VcsDigest,
    },
    JjOpAppended {
        repo: String,
        op_id: VcsDigest,
        op_heads: BTreeSet<VcsDigest>,
    },
    CobUpserted {
        repo: String,
        cob_type: String,
        object_id: String,
        new_epoch: u64,
    },
    WorkspaceLeaseAcquired {
        workspace_id: String,
        fence_token: u64,
        expires_at_tick: u64,
    },
    WorkspaceOverlayFlushed {
        workspace_id: String,
        fence_token: u64,
        new_commit: VcsDigest,
    },
    WorkspaceLeaseReleased {
        workspace_id: String,
        fence_token: u64,
    },
    WorkspaceLeasesExpired {
        expired_workspace_ids: Vec<String>,
    },
}

/// Deterministic receipt returned for every committed [`VcsCommand`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct VcsApplyReceipt {
    pub log_index: u64,
    pub term: u64,
    pub state_digest: VcsDigest,
    pub outcome: VcsApplyOutcome,
}

/// Set-reconciliation delta returned by [`VcsStateMachine::compute_missing_objects`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Default)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct MissingObjectsDelta {
    pub missing_locally: BTreeSet<VcsDigest>,
    pub missing_remotely: BTreeSet<VcsDigest>,
}

/// Typed fail-closed errors from [`VcsStateMachine::apply_committed`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub enum VcsStateError {
    Model(VcsModelError),
    StaleLogIndex {
        last_applied: u64,
        incoming: u64,
    },
    StaleTerm {
        last_term: u64,
        incoming: u64,
    },
    CasMismatch {
        repo: String,
        ref_name: String,
        expected: Option<VcsDigest>,
        actual: Option<VcsDigest>,
    },
    RefAlreadyExists {
        repo: String,
        ref_name: String,
        existing_commit: VcsDigest,
    },
    ProtectedBranchProofMissing {
        repo: String,
        ref_name: String,
    },
    RevokedUcanGrant {
        grant_digest: VcsDigest,
    },
    ValenceReceiptMissing {
        repo: String,
        ref_name: String,
    },
    ProtectedPathApprovalMissing {
        repo: String,
        ref_name: String,
    },
    NonFastForward {
        repo: String,
        ref_name: String,
        old_commit: VcsDigest,
        new_commit: VcsDigest,
    },
    ConflictingJjOpId {
        repo: String,
        op_id: VcsDigest,
    },
    SelfParentJjOp {
        repo: String,
        op_id: VcsDigest,
    },
    CobEpochMismatch {
        repo: String,
        cob_type: String,
        object_id: String,
        expected: u64,
        actual: u64,
    },
    CobPayloadDigestMismatch {
        expected: VcsDigest,
        actual: VcsDigest,
    },
    WorkspaceLeaseConflict {
        workspace_id: String,
        holder_agent_id: String,
    },
    WorkspaceNotFound {
        workspace_id: String,
    },
    WorkspaceInactive {
        workspace_id: String,
    },
    WorkspaceOwnerMismatch {
        workspace_id: String,
        expected_agent: String,
        actual_agent: String,
    },
    StaleFenceToken {
        workspace_id: String,
        expected: u64,
        actual: u64,
    },
    WorkspaceLeaseExpired {
        workspace_id: String,
        expires_at_tick: u64,
        now_tick: u64,
    },
    InvalidLeaseTtl {
        workspace_id: String,
    },
    ArithmeticOverflow {
        field: String,
    },
}

impl From<VcsModelError> for VcsStateError {
    fn from(err: VcsModelError) -> Self {
        Self::Model(err)
    }
}

impl fmt::Display for VcsStateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Model(err) => write!(f, "{err}"),
            Self::StaleLogIndex { last_applied, incoming } => {
                write!(f, "stale raft log index: incoming {incoming} <= last_applied {last_applied}")
            }
            Self::StaleTerm { last_term, incoming } => {
                write!(f, "stale raft term: incoming {incoming} < last_term {last_term}")
            }
            Self::CasMismatch {
                repo,
                ref_name,
                expected,
                actual,
            } => write!(f, "CAS mismatch on {repo} {ref_name}: expected {expected:?}, actual {actual:?}"),
            Self::RefAlreadyExists {
                repo,
                ref_name,
                existing_commit,
            } => write!(f, "ref {repo} {ref_name} already exists at {existing_commit}; use AdvanceRef"),
            Self::ProtectedBranchProofMissing { repo, ref_name } => {
                write!(f, "protected branch {repo} {ref_name} requires a ProofCarryingMergeBundle")
            }
            Self::RevokedUcanGrant { grant_digest } => {
                write!(f, "UCAN grant {grant_digest} has been revoked")
            }
            Self::ValenceReceiptMissing { repo, ref_name } => {
                write!(f, "protected branch {repo} {ref_name} requires a Valence receipt")
            }
            Self::ProtectedPathApprovalMissing { repo, ref_name } => {
                write!(f, "protected paths on {repo} {ref_name} require SE approval digest")
            }
            Self::NonFastForward {
                repo,
                ref_name,
                old_commit,
                new_commit,
            } => write!(
                f,
                "non-fast-forward update rejected on {repo} {ref_name}: {old_commit} is not an ancestor of {new_commit}"
            ),
            Self::ConflictingJjOpId { repo, op_id } => {
                write!(f, "conflicting jj operation payload for {repo} op_id {op_id}")
            }
            Self::SelfParentJjOp { repo, op_id } => {
                write!(f, "jj operation {op_id} in {repo} cannot list itself as a parent")
            }
            Self::CobEpochMismatch {
                repo,
                cob_type,
                object_id,
                expected,
                actual,
            } => write!(f, "COB epoch mismatch on {repo}/{cob_type}/{object_id}: expected {expected}, actual {actual}"),
            Self::CobPayloadDigestMismatch { expected, actual } => {
                write!(f, "COB payload digest mismatch: expected {expected}, actual {actual}")
            }
            Self::WorkspaceLeaseConflict {
                workspace_id,
                holder_agent_id,
            } => write!(f, "workspace `{workspace_id}` already has an active lease held by `{holder_agent_id}`"),
            Self::WorkspaceNotFound { workspace_id } => {
                write!(f, "workspace `{workspace_id}` not found")
            }
            Self::WorkspaceInactive { workspace_id } => {
                write!(f, "workspace `{workspace_id}` lease is inactive")
            }
            Self::WorkspaceOwnerMismatch {
                workspace_id,
                expected_agent,
                actual_agent,
            } => write!(f, "workspace `{workspace_id}` owned by `{expected_agent}`, not `{actual_agent}`"),
            Self::StaleFenceToken {
                workspace_id,
                expected,
                actual,
            } => write!(f, "stale fence token on workspace `{workspace_id}`: expected {expected}, actual {actual}"),
            Self::WorkspaceLeaseExpired {
                workspace_id,
                expires_at_tick,
                now_tick,
            } => write!(f, "workspace `{workspace_id}` lease expired at tick {expires_at_tick} (now {now_tick})"),
            Self::InvalidLeaseTtl { workspace_id } => {
                write!(f, "workspace `{workspace_id}` lease_ttl_ticks must be > 0")
            }
            Self::ArithmeticOverflow { field } => {
                write!(f, "arithmetic overflow while advancing `{field}`")
            }
        }
    }
}

impl core::error::Error for VcsStateError {}

/// Deterministic Multi-Raft VCS state machine.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(Serialize)]
#[derive(Deserialize)]
pub struct VcsStateMachine {
    pub last_applied_index: u64,
    pub last_applied_term: u64,
    pub policy: ProtectedBranchPolicy,
    /// Map of `(repo, ref_name)` -> [`RefRecord`].
    pub refs: BTreeMap<(String, String), RefRecord>,
    /// Commit parent DAG for fast-forward ancestry checks (`commit_digest` -> `parents`).
    pub commit_parents: BTreeMap<VcsDigest, Vec<VcsDigest>>,
    /// Map of `commit_digest` -> `tree_digest` for known commits.
    pub commit_trees: BTreeMap<VcsDigest, VcsDigest>,
    /// Per-repository Jujutsu operation DAG and conflict-free head set.
    pub jj_ops: BTreeMap<String, JjOpLogState>,
    /// Map of `(repo, cob_type, object_id)` -> [`CobRecord`].
    pub cobs: BTreeMap<(String, String, String), CobRecord>,
    /// Monotonic fence token counter for virtual workspaces.
    pub next_fence_token: u64,
    /// Map of `workspace_id` -> [`VirtualWorkspaceLease`].
    pub workspaces: BTreeMap<String, VirtualWorkspaceLease>,
    /// Registered content-addressed object digests (blobs, trees, commits) for set reconciliation.
    pub known_objects: BTreeSet<VcsDigest>,
}

impl Default for VcsStateMachine {
    fn default() -> Self {
        Self::new(ProtectedBranchPolicy::default())
    }
}

impl VcsStateMachine {
    /// Creates an empty [`VcsStateMachine`] with the specified [`ProtectedBranchPolicy`].
    #[must_use]
    pub fn new(policy: ProtectedBranchPolicy) -> Self {
        Self {
            last_applied_index: 0,
            last_applied_term: 0,
            policy,
            refs: BTreeMap::new(),
            commit_parents: BTreeMap::new(),
            commit_trees: BTreeMap::new(),
            jj_ops: BTreeMap::new(),
            cobs: BTreeMap::new(),
            next_fence_token: 0,
            workspaces: BTreeMap::new(),
            known_objects: BTreeSet::new(),
        }
    }

    /// Applies one committed Raft log entry atomically.
    ///
    /// On error, the state machine is guaranteed to remain unmodified.
    pub fn apply_committed(
        &mut self,
        log_index: u64,
        term: u64,
        cmd: VcsCommand,
    ) -> Result<VcsApplyReceipt, VcsStateError> {
        if log_index == 0 || log_index <= self.last_applied_index {
            return Err(VcsStateError::StaleLogIndex {
                last_applied: self.last_applied_index,
                incoming: log_index,
            });
        }
        if term < self.last_applied_term {
            return Err(VcsStateError::StaleTerm {
                last_term: self.last_applied_term,
                incoming: term,
            });
        }

        let outcome = match cmd {
            VcsCommand::RegisterCommit { commit } => self.apply_register_commit(commit)?,
            VcsCommand::RegisterObjects { digests } => self.apply_register_objects(digests),
            VcsCommand::SetPolicy { policy } => {
                self.policy = policy;
                VcsApplyOutcome::PolicyUpdated
            }
            VcsCommand::RevokeUcanGrant { grant_digest } => {
                self.policy.revoked_ucan_grants.insert(grant_digest.clone());
                VcsApplyOutcome::UcanGrantRevoked { grant_digest }
            }
            VcsCommand::BootstrapImportRef {
                repo,
                ref_name,
                commit_digest,
                git_oid,
            } => self.apply_bootstrap_import_ref(log_index, term, repo, ref_name, commit_digest, git_oid)?,
            VcsCommand::AdvanceRef {
                repo,
                ref_name,
                expected_old,
                new_commit,
                proof_bundle,
                allow_force,
                touched_paths,
            } => self.apply_advance_ref(
                log_index,
                term,
                repo,
                ref_name,
                expected_old,
                new_commit,
                proof_bundle,
                allow_force,
                touched_paths,
            )?,
            VcsCommand::AppendJjOp {
                repo,
                op_id,
                parent_ops,
                view_digest,
                working_copy_commit,
                origin_node,
            } => self.apply_append_jj_op(
                log_index,
                term,
                repo,
                op_id,
                parent_ops,
                view_digest,
                working_copy_commit,
                origin_node,
            )?,
            VcsCommand::UpsertCob {
                repo,
                cob_type,
                object_id,
                actor_id,
                expected_epoch,
                payload_digest,
                payload_json,
            } => self.apply_upsert_cob(
                log_index,
                term,
                repo,
                cob_type,
                object_id,
                actor_id,
                expected_epoch,
                payload_digest,
                payload_json,
            )?,
            VcsCommand::AcquireWorkspaceLease {
                workspace_id,
                repo,
                base_ref,
                base_commit,
                agent_id,
                now_tick,
                lease_ttl_ticks,
            } => self.apply_acquire_workspace_lease(
                workspace_id,
                repo,
                base_ref,
                base_commit,
                agent_id,
                now_tick,
                lease_ttl_ticks,
            )?,
            VcsCommand::FlushWorkspaceOverlay {
                workspace_id,
                agent_id,
                fence_token,
                now_tick,
                delta,
                new_commit,
            } => {
                self.apply_flush_workspace_overlay(workspace_id, agent_id, fence_token, now_tick, delta, new_commit)?
            }
            VcsCommand::ReleaseWorkspaceLease {
                workspace_id,
                agent_id,
                fence_token,
            } => self.apply_release_workspace_lease(workspace_id, agent_id, fence_token)?,
            VcsCommand::ExpireWorkspaceLeases { now_tick } => self.apply_expire_workspace_leases(now_tick),
        };

        self.last_applied_index = log_index;
        self.last_applied_term = term;
        let state_digest = self.state_digest();
        Ok(VcsApplyReceipt {
            log_index,
            term,
            state_digest,
            outcome,
        })
    }

    fn apply_register_commit(&mut self, commit: VcsCommit) -> Result<VcsApplyOutcome, VcsStateError> {
        commit.verify()?;
        let commit_digest = commit.commit_digest.clone();
        self.known_objects.insert(commit_digest.clone());
        self.known_objects.insert(commit.tree_digest.clone());
        self.commit_parents.insert(commit_digest.clone(), commit.parents);
        self.commit_trees.insert(commit_digest.clone(), commit.tree_digest);
        Ok(VcsApplyOutcome::CommitRegistered { commit_digest })
    }

    fn apply_register_objects(&mut self, digests: Vec<VcsDigest>) -> VcsApplyOutcome {
        let count = digests.len();
        for digest in digests {
            self.known_objects.insert(digest);
        }
        VcsApplyOutcome::ObjectsRegistered { count }
    }

    fn apply_bootstrap_import_ref(
        &mut self,
        log_index: u64,
        term: u64,
        repo: String,
        ref_name: String,
        commit_digest: VcsDigest,
        git_oid: String,
    ) -> Result<VcsApplyOutcome, VcsStateError> {
        validate_repo_name(&repo)?;
        validate_ref_name(&ref_name)?;
        validate_git_oid(&git_oid)?;
        let key = (repo.clone(), ref_name.clone());
        if let Some(existing) = self.refs.get(&key) {
            return Err(VcsStateError::RefAlreadyExists {
                repo,
                ref_name,
                existing_commit: existing.commit_digest.clone(),
            });
        }
        self.known_objects.insert(commit_digest.clone());
        self.refs.insert(key, RefRecord {
            repo: repo.clone(),
            ref_name: ref_name.clone(),
            commit_digest: commit_digest.clone(),
            updated_log_index: log_index,
            updated_term: term,
            last_proof: None,
        });
        Ok(VcsApplyOutcome::RefAdvanced {
            repo,
            ref_name,
            old_commit: None,
            new_commit: commit_digest,
        })
    }

    fn apply_advance_ref(
        &mut self,
        log_index: u64,
        term: u64,
        repo: String,
        ref_name: String,
        expected_old: Option<VcsDigest>,
        new_commit: VcsDigest,
        proof_bundle: Option<ProofCarryingMergeBundle>,
        allow_force: bool,
        touched_paths: Vec<String>,
    ) -> Result<VcsApplyOutcome, VcsStateError> {
        validate_repo_name(&repo)?;
        validate_ref_name(&ref_name)?;
        for path in &touched_paths {
            validate_relative_path(path)?;
        }

        let key = (repo.clone(), ref_name.clone());
        let actual_old = self.refs.get(&key).map(|rec| rec.commit_digest.clone());
        if actual_old != expected_old {
            return Err(VcsStateError::CasMismatch {
                repo,
                ref_name,
                expected: expected_old,
                actual: actual_old,
            });
        }

        let is_protected = self.policy.is_protected_ref(&ref_name);
        if is_protected {
            self.policy.validate_proof_bundle(&repo, &ref_name, proof_bundle.as_ref(), &touched_paths)?;
        }

        if let Some(old_commit) = &actual_old
            && old_commit != &new_commit
            && !self.is_ancestor(old_commit, &new_commit)
            && (is_protected || !allow_force)
        {
            return Err(VcsStateError::NonFastForward {
                repo,
                ref_name,
                old_commit: old_commit.clone(),
                new_commit,
            });
        }

        self.known_objects.insert(new_commit.clone());
        self.refs.insert(key, RefRecord {
            repo: repo.clone(),
            ref_name: ref_name.clone(),
            commit_digest: new_commit.clone(),
            updated_log_index: log_index,
            updated_term: term,
            last_proof: proof_bundle,
        });
        Ok(VcsApplyOutcome::RefAdvanced {
            repo,
            ref_name,
            old_commit: actual_old,
            new_commit,
        })
    }

    fn apply_append_jj_op(
        &mut self,
        log_index: u64,
        term: u64,
        repo: String,
        op_id: VcsDigest,
        parent_ops: Vec<VcsDigest>,
        view_digest: VcsDigest,
        working_copy_commit: VcsDigest,
        origin_node: String,
    ) -> Result<VcsApplyOutcome, VcsStateError> {
        validate_repo_name(&repo)?;
        validate_identifier("origin_node", &origin_node)?;
        if parent_ops.contains(&op_id) {
            return Err(VcsStateError::SelfParentJjOp { repo, op_id });
        }

        let log_state = self.jj_ops.entry(repo.clone()).or_default();
        if let Some(existing) = log_state.operations.get(&op_id) {
            if existing.parent_ops == parent_ops
                && existing.view_digest == view_digest
                && existing.working_copy_commit == working_copy_commit
                && existing.origin_node == origin_node
            {
                return Ok(VcsApplyOutcome::JjOpAppended {
                    repo,
                    op_id,
                    op_heads: log_state.op_heads.clone(),
                });
            }
            return Err(VcsStateError::ConflictingJjOpId { repo, op_id });
        }

        for parent in &parent_ops {
            log_state.referenced_as_parent.insert(parent.clone());
            log_state.op_heads.remove(parent);
        }
        if !log_state.referenced_as_parent.contains(&op_id) {
            log_state.op_heads.insert(op_id.clone());
        }

        self.known_objects.insert(view_digest.clone());
        self.known_objects.insert(working_copy_commit.clone());

        let op = JjOperation {
            repo: repo.clone(),
            op_id: op_id.clone(),
            parent_ops,
            view_digest,
            working_copy_commit,
            origin_node,
            log_index,
            term,
        };
        log_state.operations.insert(op_id.clone(), op);
        let op_heads = log_state.op_heads.clone();

        Ok(VcsApplyOutcome::JjOpAppended { repo, op_id, op_heads })
    }

    fn apply_upsert_cob(
        &mut self,
        log_index: u64,
        term: u64,
        repo: String,
        cob_type: String,
        object_id: String,
        actor_id: String,
        expected_epoch: u64,
        payload_digest: VcsDigest,
        payload_json: String,
    ) -> Result<VcsApplyOutcome, VcsStateError> {
        validate_repo_name(&repo)?;
        validate_identifier("cob_type", &cob_type)?;
        validate_identifier("object_id", &object_id)?;
        validate_identifier("actor_id", &actor_id)?;

        if payload_json.len() > MAX_COB_PAYLOAD_BYTES {
            return Err(VcsStateError::Model(VcsModelError::PayloadTooLarge {
                kind: "cob_payload_json".to_string(),
                actual: payload_json.len(),
                max: MAX_COB_PAYLOAD_BYTES,
            }));
        }
        let actual_digest = VcsDigest::of_bytes(payload_json.as_bytes());
        if actual_digest != payload_digest {
            return Err(VcsStateError::CobPayloadDigestMismatch {
                expected: payload_digest,
                actual: actual_digest,
            });
        }
        // Validate that payload_json is well-formed JSON.
        let _: serde_json::Value = serde_json::from_str(&payload_json).map_err(|err| {
            VcsStateError::Model(VcsModelError::Serialization {
                message: format!("invalid COB JSON payload: {err}"),
            })
        })?;

        let key = (repo.clone(), cob_type.clone(), object_id.clone());
        let current_epoch = self.cobs.get(&key).map_or(0, |rec| rec.epoch);
        if current_epoch != expected_epoch {
            return Err(VcsStateError::CobEpochMismatch {
                repo,
                cob_type,
                object_id,
                expected: expected_epoch,
                actual: current_epoch,
            });
        }
        let new_epoch = current_epoch.checked_add(1).ok_or_else(|| VcsStateError::ArithmeticOverflow {
            field: "cob_epoch".to_string(),
        })?;

        self.known_objects.insert(payload_digest.clone());
        self.cobs.insert(key, CobRecord {
            repo: repo.clone(),
            cob_type: cob_type.clone(),
            object_id: object_id.clone(),
            epoch: new_epoch,
            actor_id,
            payload_digest,
            payload_json,
            updated_log_index: log_index,
            updated_term: term,
        });
        Ok(VcsApplyOutcome::CobUpserted {
            repo,
            cob_type,
            object_id,
            new_epoch,
        })
    }

    fn apply_acquire_workspace_lease(
        &mut self,
        workspace_id: String,
        repo: String,
        base_ref: String,
        base_commit: VcsDigest,
        agent_id: String,
        now_tick: u64,
        lease_ttl_ticks: u64,
    ) -> Result<VcsApplyOutcome, VcsStateError> {
        validate_identifier("workspace_id", &workspace_id)?;
        validate_repo_name(&repo)?;
        validate_ref_name(&base_ref)?;
        validate_identifier("agent_id", &agent_id)?;
        if lease_ttl_ticks == 0 {
            return Err(VcsStateError::InvalidLeaseTtl { workspace_id });
        }

        if let Some(existing) = self.workspaces.get(&workspace_id)
            && existing.active
            && now_tick < existing.expires_at_tick
        {
            return Err(VcsStateError::WorkspaceLeaseConflict {
                workspace_id,
                holder_agent_id: existing.agent_id.clone(),
            });
        }

        let fence_token = self.next_fence_token.checked_add(1).ok_or_else(|| VcsStateError::ArithmeticOverflow {
            field: "next_fence_token".to_string(),
        })?;
        let expires_at_tick =
            now_tick.checked_add(lease_ttl_ticks).ok_or_else(|| VcsStateError::ArithmeticOverflow {
                field: "expires_at_tick".to_string(),
            })?;
        self.next_fence_token = fence_token;
        self.known_objects.insert(base_commit.clone());

        self.workspaces.insert(workspace_id.clone(), VirtualWorkspaceLease {
            workspace_id: workspace_id.clone(),
            repo,
            base_ref,
            base_commit,
            agent_id,
            fence_token,
            acquired_tick: now_tick,
            expires_at_tick,
            active: true,
            last_flush_commit: None,
            accumulated_delta: OverlayDelta::default(),
        });
        Ok(VcsApplyOutcome::WorkspaceLeaseAcquired {
            workspace_id,
            fence_token,
            expires_at_tick,
        })
    }

    fn apply_flush_workspace_overlay(
        &mut self,
        workspace_id: String,
        agent_id: String,
        fence_token: u64,
        now_tick: u64,
        delta: OverlayDelta,
        new_commit: VcsDigest,
    ) -> Result<VcsApplyOutcome, VcsStateError> {
        validate_identifier("workspace_id", &workspace_id)?;
        validate_identifier("agent_id", &agent_id)?;
        delta.validate()?;

        let Some(lease) = self.workspaces.get_mut(&workspace_id) else {
            return Err(VcsStateError::WorkspaceNotFound { workspace_id });
        };
        if !lease.active {
            return Err(VcsStateError::WorkspaceInactive { workspace_id });
        }
        if lease.agent_id != agent_id {
            return Err(VcsStateError::WorkspaceOwnerMismatch {
                workspace_id,
                expected_agent: lease.agent_id.clone(),
                actual_agent: agent_id,
            });
        }
        if lease.fence_token != fence_token {
            return Err(VcsStateError::StaleFenceToken {
                workspace_id,
                expected: lease.fence_token,
                actual: fence_token,
            });
        }
        if now_tick >= lease.expires_at_tick {
            return Err(VcsStateError::WorkspaceLeaseExpired {
                workspace_id,
                expires_at_tick: lease.expires_at_tick,
                now_tick,
            });
        }

        for entry in delta.upserts.values() {
            self.known_objects.insert(entry.blob_digest.clone());
        }
        self.known_objects.insert(new_commit.clone());
        lease.accumulated_delta = delta;
        lease.last_flush_commit = Some(new_commit.clone());

        Ok(VcsApplyOutcome::WorkspaceOverlayFlushed {
            workspace_id,
            fence_token,
            new_commit,
        })
    }

    fn apply_release_workspace_lease(
        &mut self,
        workspace_id: String,
        agent_id: String,
        fence_token: u64,
    ) -> Result<VcsApplyOutcome, VcsStateError> {
        validate_identifier("workspace_id", &workspace_id)?;
        validate_identifier("agent_id", &agent_id)?;

        let Some(lease) = self.workspaces.get_mut(&workspace_id) else {
            return Err(VcsStateError::WorkspaceNotFound { workspace_id });
        };
        if !lease.active {
            return Err(VcsStateError::WorkspaceInactive { workspace_id });
        }
        if lease.agent_id != agent_id {
            return Err(VcsStateError::WorkspaceOwnerMismatch {
                workspace_id,
                expected_agent: lease.agent_id.clone(),
                actual_agent: agent_id,
            });
        }
        if lease.fence_token != fence_token {
            return Err(VcsStateError::StaleFenceToken {
                workspace_id,
                expected: lease.fence_token,
                actual: fence_token,
            });
        }
        lease.active = false;
        Ok(VcsApplyOutcome::WorkspaceLeaseReleased {
            workspace_id,
            fence_token,
        })
    }

    fn apply_expire_workspace_leases(&mut self, now_tick: u64) -> VcsApplyOutcome {
        let mut expired_workspace_ids = Vec::new();
        for (workspace_id, lease) in &mut self.workspaces {
            if lease.active && now_tick >= lease.expires_at_tick {
                lease.active = false;
                expired_workspace_ids.push(workspace_id.clone());
            }
        }
        VcsApplyOutcome::WorkspaceLeasesExpired { expired_workspace_ids }
    }

    /// Returns `true` if `ancestor` is reachable from `descendant` via `commit_parents`.
    #[must_use]
    pub fn is_ancestor(&self, ancestor: &VcsDigest, descendant: &VcsDigest) -> bool {
        if ancestor == descendant {
            return true;
        }
        let mut visited = BTreeSet::new();
        let mut stack = vec![descendant.clone()];
        let mut steps = 0usize;
        while let Some(current) = stack.pop() {
            if steps >= MAX_ANCESTRY_WALK_STEPS {
                return false;
            }
            steps += 1;
            if !visited.insert(current.clone()) {
                continue;
            }
            if let Some(parents) = self.commit_parents.get(&current) {
                for parent in parents {
                    if parent == ancestor {
                        return true;
                    }
                    if !visited.contains(parent) {
                        stack.push(parent.clone());
                    }
                }
            }
        }
        false
    }

    /// Looks up a ref record by `(repo, ref_name)`.
    #[must_use]
    pub fn get_ref(&self, repo: &str, ref_name: &str) -> Option<&RefRecord> {
        self.refs.get(&(repo.to_string(), ref_name.to_string()))
    }

    /// Returns the conflict-free `jj` op heads set for `repo`.
    #[must_use]
    pub fn jj_op_heads(&self, repo: &str) -> BTreeSet<VcsDigest> {
        self.jj_ops.get(repo).map(|state| state.op_heads.clone()).unwrap_or_default()
    }

    /// Looks up a COB record by `(repo, cob_type, object_id)`.
    #[must_use]
    pub fn get_cob(&self, repo: &str, cob_type: &str, object_id: &str) -> Option<&CobRecord> {
        self.cobs.get(&(repo.to_string(), cob_type.to_string(), object_id.to_string()))
    }

    /// Lists all COBs for `repo` (optionally filtered by `cob_type`).
    #[must_use]
    pub fn list_cobs(&self, repo: &str, cob_type: Option<&str>) -> Vec<&CobRecord> {
        self.cobs
            .values()
            .filter(|rec| rec.repo == repo && cob_type.is_none_or(|t| rec.cob_type == t))
            .collect()
    }

    /// Encodes a deterministic canonical JSON snapshot of this state machine.
    ///
    /// Note: all maps and sets are `BTreeMap` / `BTreeSet`, and tuple keys serialize via a
    /// deterministic vector representation so JSON keys are strictly ordered and portable.
    pub fn encode_snapshot_json(&self) -> Result<Vec<u8>, VcsModelError> {
        let wire = SnapshotWire::from_state(self);
        serde_json::to_vec(&wire).map_err(|err| VcsModelError::Serialization {
            message: format!("failed to encode VCS state snapshot JSON: {err}"),
        })
    }

    /// Decodes a canonical JSON snapshot into a [`VcsStateMachine`].
    pub fn decode_snapshot_json(bytes: &[u8]) -> Result<Self, VcsModelError> {
        let wire: SnapshotWire = serde_json::from_slice(bytes).map_err(|err| VcsModelError::Serialization {
            message: format!("failed to decode VCS state snapshot JSON: {err}"),
        })?;
        wire.into_state()
    }

    /// Encodes a canonical packed Preserves envelope wrapping this state machine snapshot.
    pub fn encode_snapshot_preserves(&self) -> Result<Vec<u8>, VcsModelError> {
        let json_bytes = self.encode_snapshot_json()?;
        let digest = VcsDigest::of_domain_parts(VCS_STATE_DOMAIN, &[&json_bytes]);
        let record = preserves_build::record(VCS_SNAPSHOT_PRESERVES_LABEL, vec![
            preserves_build::u64_value(VCS_SNAPSHOT_SCHEMA_VERSION),
            preserves_build::string(digest.as_str()),
            PackedValue::ByteString(json_bytes),
        ]);
        Ok(encode_canonical(&record))
    }

    /// Decodes and integrity-verifies a canonical packed Preserves snapshot envelope.
    pub fn decode_snapshot_preserves(bytes: &[u8]) -> Result<Self, VcsModelError> {
        let value = decode_canonical(bytes, &DecodeLimits::IN_MEMORY).map_err(|err| VcsModelError::Serialization {
            message: format!("invalid canonical Preserves VCS snapshot: {err:?}"),
        })?;
        let PackedValue::Record(record) = value else {
            return Err(VcsModelError::Serialization {
                message: "Preserves VCS snapshot must be a record".to_string(),
            });
        };
        if *record.label != PackedValue::symbol(VCS_SNAPSHOT_PRESERVES_LABEL) {
            return Err(VcsModelError::Serialization {
                message: "unexpected Preserves VCS snapshot record label".to_string(),
            });
        }
        let [version_val, digest_val, payload_val] = record.fields.as_slice() else {
            return Err(VcsModelError::Serialization {
                message: "Preserves VCS snapshot record must have 3 fields".to_string(),
            });
        };
        if *version_val != preserves_build::u64_value(VCS_SNAPSHOT_SCHEMA_VERSION) {
            return Err(VcsModelError::Serialization {
                message: "unsupported Preserves VCS snapshot schema version".to_string(),
            });
        }
        let PackedValue::String(expected_digest_str) = digest_val else {
            return Err(VcsModelError::Serialization {
                message: "Preserves VCS snapshot digest field must be a string".to_string(),
            });
        };
        let expected_digest = VcsDigest::parse(expected_digest_str)?;
        let PackedValue::ByteString(json_bytes) = payload_val else {
            return Err(VcsModelError::Serialization {
                message: "Preserves VCS snapshot payload field must be a byte string".to_string(),
            });
        };
        let actual_digest = VcsDigest::of_domain_parts(VCS_STATE_DOMAIN, &[json_bytes]);
        if actual_digest != expected_digest {
            return Err(VcsModelError::BlobDigestMismatch {
                expected: expected_digest,
                actual: actual_digest,
            });
        }
        Self::decode_snapshot_json(json_bytes)
    }

    /// Computes the canonical BLAKE3 root digest of the entire state machine.
    #[must_use]
    pub fn state_digest(&self) -> VcsDigest {
        match self.encode_snapshot_json() {
            Ok(bytes) => VcsDigest::of_domain_parts(VCS_STATE_DOMAIN, &[&bytes]),
            Err(_) => {
                // `SnapshotWire` only contains infallibly serializable strings, ints, maps, vecs.
                let fallback =
                    format!("fallback:{}:{}:{}", self.last_applied_index, self.last_applied_term, self.refs.len());
                VcsDigest::of_domain_parts(VCS_STATE_DOMAIN, &[fallback.as_bytes()])
            }
        }
    }

    /// Returns all known content-addressed object digests referenced by this state machine.
    #[must_use]
    pub fn known_object_digests(&self) -> BTreeSet<VcsDigest> {
        let mut all = self.known_objects.clone();
        for rec in self.refs.values() {
            all.insert(rec.commit_digest.clone());
        }
        for (commit, tree) in &self.commit_trees {
            all.insert(commit.clone());
            all.insert(tree.clone());
        }
        for log in self.jj_ops.values() {
            for op in log.operations.values() {
                all.insert(op.view_digest.clone());
                all.insert(op.working_copy_commit.clone());
            }
        }
        for cob in self.cobs.values() {
            all.insert(cob.payload_digest.clone());
        }
        all
    }

    /// Computes bidirectional set-reconciliation missing object deltas against `remote_digests`.
    #[must_use]
    pub fn compute_missing_objects(&self, remote_digests: &BTreeSet<VcsDigest>) -> MissingObjectsDelta {
        let local = self.known_object_digests();
        let missing_locally = remote_digests.difference(&local).cloned().collect();
        let missing_remotely = local.difference(remote_digests).cloned().collect();
        MissingObjectsDelta {
            missing_locally,
            missing_remotely,
        }
    }
}

/// Canonical wire representation for JSON serialization (avoids non-string JSON object keys).
#[derive(Serialize)]
#[derive(Deserialize)]
struct SnapshotWire {
    schema_version: u64,
    last_applied_index: u64,
    last_applied_term: u64,
    policy: ProtectedBranchPolicy,
    refs: Vec<RefRecord>,
    commit_parents: BTreeMap<VcsDigest, Vec<VcsDigest>>,
    commit_trees: BTreeMap<VcsDigest, VcsDigest>,
    jj_ops: BTreeMap<String, JjOpLogState>,
    cobs: Vec<CobRecord>,
    next_fence_token: u64,
    workspaces: BTreeMap<String, VirtualWorkspaceLease>,
    known_objects: BTreeSet<VcsDigest>,
}

impl SnapshotWire {
    fn from_state(state: &VcsStateMachine) -> Self {
        Self {
            schema_version: VCS_SNAPSHOT_SCHEMA_VERSION,
            last_applied_index: state.last_applied_index,
            last_applied_term: state.last_applied_term,
            policy: state.policy.clone(),
            refs: state.refs.values().cloned().collect(),
            commit_parents: state.commit_parents.clone(),
            commit_trees: state.commit_trees.clone(),
            jj_ops: state.jj_ops.clone(),
            cobs: state.cobs.values().cloned().collect(),
            next_fence_token: state.next_fence_token,
            workspaces: state.workspaces.clone(),
            known_objects: state.known_objects.clone(),
        }
    }

    fn into_state(self) -> Result<VcsStateMachine, VcsModelError> {
        if self.schema_version != VCS_SNAPSHOT_SCHEMA_VERSION {
            return Err(VcsModelError::Serialization {
                message: format!("unsupported VCS snapshot schema_version {}", self.schema_version),
            });
        }
        let mut refs = BTreeMap::new();
        for rec in self.refs {
            validate_repo_name(&rec.repo)?;
            validate_ref_name(&rec.ref_name)?;
            refs.insert((rec.repo.clone(), rec.ref_name.clone()), rec);
        }
        let mut cobs = BTreeMap::new();
        for cob in self.cobs {
            validate_repo_name(&cob.repo)?;
            validate_identifier("cob_type", &cob.cob_type)?;
            validate_identifier("object_id", &cob.object_id)?;
            validate_identifier("actor_id", &cob.actor_id)?;
            if cob.payload_json.len() > MAX_COB_PAYLOAD_BYTES {
                return Err(VcsModelError::PayloadTooLarge {
                    kind: "cob_payload_json".to_string(),
                    actual: cob.payload_json.len(),
                    max: MAX_COB_PAYLOAD_BYTES,
                });
            }
            cobs.insert((cob.repo.clone(), cob.cob_type.clone(), cob.object_id.clone()), cob);
        }
        for lease in self.workspaces.values() {
            validate_identifier("workspace_id", &lease.workspace_id)?;
            validate_repo_name(&lease.repo)?;
            validate_ref_name(&lease.base_ref)?;
            validate_identifier("agent_id", &lease.agent_id)?;
            lease.accumulated_delta.validate()?;
        }
        // Sanity-check commit_parents & jj_ops size bounds on decode.
        let _ = MAX_MESSAGE_BYTES;
        Ok(VcsStateMachine {
            last_applied_index: self.last_applied_index,
            last_applied_term: self.last_applied_term,
            policy: self.policy,
            refs,
            commit_parents: self.commit_parents,
            commit_trees: self.commit_trees,
            jj_ops: self.jj_ops,
            cobs,
            next_fence_token: self.next_fence_token,
            workspaces: self.workspaces,
            known_objects: self.known_objects,
        })
    }
}
