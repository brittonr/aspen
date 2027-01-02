//! Clap argument definitions for the standalone `aspen-vcs` CLI.

/// Root CLI arguments for the standalone `aspen-vcs` binary.
#[derive(Debug)]
#[derive(clap::Parser)]
#[command(
    name = "aspen-vcs",
    version,
    about = "Aspen-backed content-addressed VCS storage, Git/Radicle COB mirror, jj op-log sync, and CoW agent workspaces"
)]
pub struct RootArgs {
    /// Directory storing Aspen VCS CAS blobs (`blobs/`) and Redb index (`vcs.redb`).
    #[arg(long, env = "ASPEN_VCS_STORE_DIR", global = true)]
    pub store_dir: Option<std::path::PathBuf>,

    #[command(subcommand)]
    pub command: RepositorySubcommand,
}

/// Top-level `aspen-vcs` subcommands.
#[derive(Debug)]
#[derive(clap::Subcommand)]
#[octet::sealed_enum]
pub enum RepositorySubcommand {
    /// Initialize an Aspen VCS store directory.
    Init,
    /// Import a Git repository (refs, commits, trees, blobs, Radicle COBs) into Aspen VCS.
    ImportGit {
        #[arg(long)]
        repo: String,
        #[arg(long)]
        git_dir: std::path::PathBuf,
    },
    /// Export a verified ref tree from Aspen CAS to disk.
    ExportTree {
        #[arg(long)]
        repo: String,
        #[arg(long = "ref")]
        ref_name: String,
        #[arg(long)]
        target_dir: std::path::PathBuf,
    },
    /// Advance a ref via linearizable CAS and optional proof-carrying merge bundle.
    AdvanceRef {
        #[arg(long)]
        repo: String,
        #[arg(long = "ref")]
        ref_name: String,
        #[arg(long)]
        expected_old: Option<String>,
        #[arg(long)]
        new_commit: String,
        #[arg(long)]
        cairn_receipt: Option<String>,
        #[arg(long)]
        octet_receipt: Option<String>,
        #[arg(long)]
        valence_receipt: Option<String>,
        #[arg(long)]
        ucan_grant: Option<String>,
        #[arg(long)]
        se_approval: Option<String>,
        #[arg(long)]
        allow_force: bool,
        #[arg(long = "touched-path")]
        touched_paths: Vec<String>,
    },
    /// Sync a Jujutsu working copy and `.jj/repo/{op_store,op_heads}` into Aspen VCS.
    JjSync {
        #[arg(long)]
        repo: String,
        #[arg(long)]
        repo_dir: std::path::PathBuf,
        #[arg(long)]
        origin_node: String,
        #[arg(long)]
        timestamp_epoch: Option<u64>,
    },
    /// Inspect current conflict-free Jujutsu `op_heads` for a repository.
    JjHeads {
        #[arg(long)]
        repo: String,
    },
    /// Manage copy-on-write virtual agent workspaces.
    Workspace {
        #[command(subcommand)]
        action: WorkspaceSubcommand,
    },
    /// Manage replicated Radicle Collaborative Objects (COBs).
    Cob {
        #[command(subcommand)]
        action: CobSubcommand,
    },
    /// Batch-import multiple `repo_name=git_dir` specs and print `FleetMigrationReceiptV1`.
    MigrateFleet {
        /// Repeatable `<repo_name>=<git_dir_path>` specs.
        #[arg(long = "spec", required = true)]
        specs: Vec<String>,
    },
    /// Print read-only JSON status of the Aspen VCS store.
    Status,
}

/// Workspace management subcommands.
#[derive(Debug)]
#[derive(clap::Subcommand)]
#[octet::sealed_enum]
pub enum WorkspaceSubcommand {
    /// Materialize a copy-on-write agent workspace from Aspen CAS.
    Create {
        #[arg(long)]
        workspace_id: Option<String>,
        #[arg(long)]
        repo: String,
        #[arg(long = "ref")]
        ref_name: String,
        #[arg(long)]
        agent_id: String,
        #[arg(long)]
        now_tick: Option<u64>,
        #[arg(long, default_value_t = 3600)]
        lease_ttl: u64,
        #[arg(long)]
        workspace_dir: std::path::PathBuf,
    },
    /// Flush modified/added/deleted workspace files as an overlay commit.
    Flush {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        workspace_dir: std::path::PathBuf,
        #[arg(long)]
        message: String,
        #[arg(long)]
        now_tick: Option<u64>,
    },
    /// Reap expired workspace leases.
    Reap {
        #[arg(long)]
        now_tick: Option<u64>,
    },
}

/// COB management subcommands.
#[derive(Debug)]
#[derive(clap::Subcommand)]
#[octet::sealed_enum]
pub enum CobSubcommand {
    /// Upsert a Radicle COB with monotonic epoch fencing.
    Put {
        #[arg(long)]
        repo: String,
        #[arg(long)]
        cob_type: String,
        #[arg(long)]
        object_id: String,
        #[arg(long)]
        actor_id: String,
        #[arg(long)]
        expected_epoch: u64,
        #[arg(long)]
        payload_json: String,
    },
    /// List replicated COBs for a repository.
    List {
        #[arg(long)]
        repo: String,
        #[arg(long)]
        cob_type: Option<String>,
    },
}

pub(super) fn to_json_value<T: serde::Serialize>(
    value: &T,
) -> Result<serde_json::Value, crate::store::RepositoryStoreError> {
    serde_json::to_value(value).map_err(|err| crate::store::RepositoryStoreError::InvalidData {
        context: "serialize JSON output".to_string(),
        message: err.to_string(),
    })
}

pub(super) fn resolve_explicit_tick(
    flag_value: Option<u64>,
    default_now_epoch_secs: Option<u64>,
    flag_context: &str,
) -> Result<u64, crate::store::RepositoryStoreError> {
    flag_value
        .or(default_now_epoch_secs)
        .ok_or_else(|| crate::store::RepositoryStoreError::InvalidData {
            context: flag_context.to_string(),
            message: format!("explicit {flag_context} (or injected clock) is required; ambient wall clock is disabled"),
        })
}

pub(super) struct AdvanceRefRequest {
    pub(super) repo: String,
    pub(super) ref_name: String,
    pub(super) expected_old: Option<String>,
    pub(super) new_commit: String,
    pub(super) cairn_receipt: Option<String>,
    pub(super) octet_receipt: Option<String>,
    pub(super) valence_receipt: Option<String>,
    pub(super) ucan_grant: Option<String>,
    pub(super) se_approval: Option<String>,
    pub(super) allow_force: bool,
    pub(super) touched_paths: Vec<String>,
}

pub(super) fn build_optional_proof_bundle(
    req: &AdvanceRefRequest,
) -> Result<Option<molten_vcs_core::ProofCarryingMergeBundle>, crate::store::RepositoryStoreError> {
    let is_any_present = req.cairn_receipt.is_some()
        || req.octet_receipt.is_some()
        || req.valence_receipt.is_some()
        || req.ucan_grant.is_some()
        || req.se_approval.is_some();
    if !is_any_present {
        return Ok(None);
    }
    let (Some(cairn), Some(octet), Some(ucan)) =
        (req.cairn_receipt.as_deref(), req.octet_receipt.as_deref(), req.ucan_grant.as_deref())
    else {
        return Err(crate::store::RepositoryStoreError::InvalidData {
            context: "proof bundle flags".to_string(),
            message: "proof bundle requires --cairn-receipt, --octet-receipt, and --ucan-grant".to_string(),
        });
    };
    debug_assert!(is_any_present);
    debug_assert!(!cairn.is_empty() && !octet.is_empty() && !ucan.is_empty());
    Ok(Some(molten_vcs_core::ProofCarryingMergeBundle {
        cairn_receipt_blake3: molten_vcs_core::ContentDigest::parse(cairn)?,
        octet_receipt_blake3: molten_vcs_core::ContentDigest::parse(octet)?,
        valence_receipt_blake3: req
            .valence_receipt
            .as_deref()
            .map(molten_vcs_core::ContentDigest::parse)
            .transpose()?,
        ucan_grant_digest: molten_vcs_core::ContentDigest::parse(ucan)?,
        se_approval_digest: req.se_approval.as_deref().map(molten_vcs_core::ContentDigest::parse).transpose()?,
    }))
}
