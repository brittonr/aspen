//! Multi-Raft command, apply outcome, and receipt definitions for [`super::VcsStateMachine`].

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use serde::Deserialize;
use serde::Serialize;

use super::OverlayDelta;
use super::ProofCarryingMergeBundle;
use super::ProtectedBranchPolicy;
use crate::model::VcsCommit;
use crate::model::VcsDigest;

/// Replicated Multi-Raft commands applied to [`super::VcsStateMachine`].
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
