//! Multi-Raft command, apply outcome, and receipt definitions for
//! [`super::RepositoryStateMachine`].

/// Replicated Multi-Raft commands applied to [`super::RepositoryStateMachine`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub enum RepositoryCommand {
    RegisterCommit {
        commit: crate::model::CommitRecord,
    },
    RegisterObjects {
        digests: alloc::vec::Vec<crate::model::ContentDigest>,
    },
    SetPolicy {
        policy: super::ProtectedBranchPolicy,
    },
    RevokeUcanGrant {
        grant_digest: crate::model::ContentDigest,
    },
    BootstrapImportRef {
        repo: alloc::string::String,
        ref_name: alloc::string::String,
        commit_digest: crate::model::ContentDigest,
        git_oid: alloc::string::String,
    },
    AdvanceRef {
        repo: alloc::string::String,
        ref_name: alloc::string::String,
        expected_old: Option<crate::model::ContentDigest>,
        new_commit: crate::model::ContentDigest,
        proof_bundle: Option<super::ProofCarryingMergeBundle>,
        allow_force: bool,
        touched_paths: alloc::vec::Vec<alloc::string::String>,
    },
    AppendJjOp {
        repo: alloc::string::String,
        op_id: crate::model::ContentDigest,
        parent_ops: alloc::vec::Vec<crate::model::ContentDigest>,
        view_digest: crate::model::ContentDigest,
        working_copy_commit: crate::model::ContentDigest,
        origin_node: alloc::string::String,
    },
    UpsertCob {
        repo: alloc::string::String,
        cob_type: alloc::string::String,
        object_id: alloc::string::String,
        actor_id: alloc::string::String,
        expected_epoch: u64,
        payload_digest: crate::model::ContentDigest,
        payload_json: alloc::string::String,
    },
    AcquireWorkspaceLease {
        workspace_id: alloc::string::String,
        repo: alloc::string::String,
        base_ref: alloc::string::String,
        base_commit: crate::model::ContentDigest,
        agent_id: alloc::string::String,
        now_tick: u64,
        lease_ttl_ticks: u64,
    },
    FlushWorkspaceOverlay {
        workspace_id: alloc::string::String,
        agent_id: alloc::string::String,
        fence_token: u64,
        now_tick: u64,
        delta: super::OverlayDelta,
        new_commit: crate::model::ContentDigest,
    },
    ReleaseWorkspaceLease {
        workspace_id: alloc::string::String,
        agent_id: alloc::string::String,
        fence_token: u64,
    },
    ExpireWorkspaceLeases {
        now_tick: u64,
    },
}

/// Command-specific outcome returned inside [`ApplyReceipt`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub enum ApplyOutcome {
    CommitRegistered {
        commit_digest: crate::model::ContentDigest,
    },
    ObjectsRegistered {
        count: usize,
    },
    PolicyUpdated,
    UcanGrantRevoked {
        grant_digest: crate::model::ContentDigest,
    },
    RefAdvanced {
        repo: alloc::string::String,
        ref_name: alloc::string::String,
        old_commit: Option<crate::model::ContentDigest>,
        new_commit: crate::model::ContentDigest,
    },
    JjOpAppended {
        repo: alloc::string::String,
        op_id: crate::model::ContentDigest,
        op_heads: alloc::collections::BTreeSet<crate::model::ContentDigest>,
    },
    CobUpserted {
        repo: alloc::string::String,
        cob_type: alloc::string::String,
        object_id: alloc::string::String,
        new_epoch: u64,
    },
    WorkspaceLeaseAcquired {
        workspace_id: alloc::string::String,
        fence_token: u64,
        expires_at_tick: u64,
    },
    WorkspaceOverlayFlushed {
        workspace_id: alloc::string::String,
        fence_token: u64,
        new_commit: crate::model::ContentDigest,
    },
    WorkspaceLeaseReleased {
        workspace_id: alloc::string::String,
        fence_token: u64,
    },
    WorkspaceLeasesExpired {
        expired_workspace_ids: alloc::vec::Vec<alloc::string::String>,
    },
}

/// Deterministic receipt returned for every committed [`RepositoryCommand`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct ApplyReceipt {
    pub log_index: u64,
    pub term: u64,
    pub state_digest: crate::model::ContentDigest,
    pub outcome: ApplyOutcome,
}
