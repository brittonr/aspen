//! Clap CLI command parser and dispatcher for `aspen-vcs`.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use clap::Subcommand;
use molten_vcs_core::ProofCarryingMergeBundle;
use molten_vcs_core::VcsCommand;
use molten_vcs_core::VcsDigest;

use crate::git_bridge::export_git_ref;
use crate::git_bridge::import_git_repo;
use crate::git_bridge::migrate_fleet;
use crate::jj_bridge::sync_jj_repo;
use crate::store::AspenVcsStore;
use crate::store::VcsStoreError;
use crate::workspace::create_workspace;
use crate::workspace::create_workspace_with_id;
use crate::workspace::flush_workspace;
use crate::workspace::reap_workspaces;

/// Root CLI arguments for the standalone `aspen-vcs` binary.
#[derive(Debug)]
#[derive(Parser)]
#[command(
    name = "aspen-vcs",
    version,
    about = "Aspen-backed content-addressed VCS storage, Git/Radicle COB mirror, jj op-log sync, and CoW agent workspaces"
)]
pub struct RootArgs {
    /// Directory storing Aspen VCS CAS blobs (`blobs/`) and Redb index (`vcs.redb`).
    #[arg(long, env = "ASPEN_VCS_STORE_DIR", global = true)]
    pub store_dir: Option<PathBuf>,

    #[command(subcommand)]
    pub command: VcsSubcommand,
}

/// Top-level `aspen-vcs` subcommands.
#[derive(Debug)]
#[derive(Subcommand)]
pub enum VcsSubcommand {
    /// Initialize an Aspen VCS store directory.
    Init,
    /// Import a Git repository (refs, commits, trees, blobs, Radicle COBs) into Aspen VCS.
    ImportGit {
        #[arg(long)]
        repo: String,
        #[arg(long)]
        git_dir: PathBuf,
    },
    /// Export a verified ref tree from Aspen CAS to disk.
    ExportTree {
        #[arg(long)]
        repo: String,
        #[arg(long = "ref")]
        ref_name: String,
        #[arg(long)]
        target_dir: PathBuf,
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
        #[arg(long, default_value_t = false)]
        allow_force: bool,
        #[arg(long = "touched-path")]
        touched_paths: Vec<String>,
    },
    /// Sync a Jujutsu working copy and `.jj/repo/{op_store,op_heads}` into Aspen VCS.
    JjSync {
        #[arg(long)]
        repo: String,
        #[arg(long)]
        repo_dir: PathBuf,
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
#[derive(Subcommand)]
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
        workspace_dir: PathBuf,
    },
    /// Flush modified/added/deleted workspace files as an overlay commit.
    Flush {
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        workspace_dir: PathBuf,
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
#[derive(Subcommand)]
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

/// Executes the CLI and writes JSON output to stdout or structured error JSON to stderr.
pub fn run_entrypoint() -> ExitCode {
    let args = RootArgs::parse();
    match execute_args(args) {
        Ok(value) => match serde_json::to_string_pretty(&value) {
            Ok(rendered) => {
                println!("{rendered}");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("{{\"error\":\"failed to serialize CLI JSON output: {err}\"}}");
                ExitCode::FAILURE
            }
        },
        Err(err) => {
            let err_json = serde_json::json!({ "error": err.to_string() });
            eprintln!("{err_json}");
            ExitCode::FAILURE
        }
    }
}

/// Executes parsed [`RootArgs`] and returns the structured JSON response.
///
/// Subcommands that record timestamps or lease ticks require an explicit CLI flag unless invoked
/// through [`execute_args_with_clock`]; no ambient wall clock is consulted.
pub fn execute_args(args: RootArgs) -> Result<serde_json::Value, VcsStoreError> {
    execute_args_with_clock(args, None)
}

/// Executes parsed [`RootArgs`] using an explicit injected fallback epoch timestamp when a
/// subcommand's `--timestamp-epoch` or `--now-tick` flag is omitted.
pub fn execute_args_with_clock(
    args: RootArgs,
    default_now_epoch_secs: Option<u64>,
) -> Result<serde_json::Value, VcsStoreError> {
    let Some(store_dir) = args.store_dir else {
        return Err(VcsStoreError::InvalidData {
            context: "CLI arguments".to_string(),
            message: "--store-dir (or ASPEN_VCS_STORE_DIR) is required".to_string(),
        });
    };
    match args.command {
        VcsSubcommand::Init => {
            let store = AspenVcsStore::open(&store_dir)?;
            to_json_value(&store.status())
        }
        VcsSubcommand::Status => {
            let store = AspenVcsStore::open_read_only(&store_dir)?;
            to_json_value(&store.status())
        }
        VcsSubcommand::ImportGit { repo, git_dir } => {
            let mut store = AspenVcsStore::open(&store_dir)?;
            let receipt = import_git_repo(&repo, &git_dir, &mut store)?;
            to_json_value(&receipt)
        }
        VcsSubcommand::ExportTree {
            repo,
            ref_name,
            target_dir,
        } => {
            let store = AspenVcsStore::open_read_only(&store_dir)?;
            let receipt = export_git_ref(&repo, &ref_name, &target_dir, &store)?;
            to_json_value(&receipt)
        }
        VcsSubcommand::AdvanceRef {
            repo,
            ref_name,
            expected_old,
            new_commit,
            cairn_receipt,
            octet_receipt,
            valence_receipt,
            ucan_grant,
            se_approval,
            allow_force,
            touched_paths,
        } => {
            let mut store = AspenVcsStore::open(&store_dir)?;
            let expected_old_parsed = expected_old.as_deref().map(VcsDigest::parse).transpose()?;
            let new_commit_parsed = VcsDigest::parse(&new_commit)?;
            let proof_bundle = build_optional_proof_bundle(
                cairn_receipt.as_deref(),
                octet_receipt.as_deref(),
                valence_receipt.as_deref(),
                ucan_grant.as_deref(),
                se_approval.as_deref(),
            )?;
            let receipt = store.apply_command(VcsCommand::AdvanceRef {
                repo,
                ref_name,
                expected_old: expected_old_parsed,
                new_commit: new_commit_parsed,
                proof_bundle,
                allow_force,
                touched_paths,
            })?;
            to_json_value(&receipt)
        }
        VcsSubcommand::JjSync {
            repo,
            repo_dir,
            origin_node,
            timestamp_epoch,
        } => {
            let mut store = AspenVcsStore::open(&store_dir)?;
            let ts = resolve_explicit_tick(timestamp_epoch, default_now_epoch_secs, "jj-sync --timestamp-epoch")?;
            let receipt = sync_jj_repo(&repo, &repo_dir, &origin_node, ts, &mut store)?;
            to_json_value(&receipt)
        }
        VcsSubcommand::JjHeads { repo } => {
            let store = AspenVcsStore::open_read_only(&store_dir)?;
            let heads = store.state().jj_op_heads(&repo);
            Ok(serde_json::json!({
                "schema": "aspen.vcs.jj-heads.v1",
                "repo": repo,
                "op_heads": heads,
            }))
        }
        VcsSubcommand::Workspace { action } => {
            let mut store = AspenVcsStore::open(&store_dir)?;
            match action {
                WorkspaceSubcommand::Create {
                    workspace_id,
                    repo,
                    ref_name,
                    agent_id,
                    now_tick,
                    lease_ttl,
                    workspace_dir,
                } => {
                    let tick = resolve_explicit_tick(now_tick, default_now_epoch_secs, "workspace create --now-tick")?;
                    let manifest = match workspace_id {
                        Some(id) => create_workspace_with_id(
                            &id,
                            &repo,
                            &ref_name,
                            &agent_id,
                            tick,
                            lease_ttl,
                            &workspace_dir,
                            &mut store,
                        )?,
                        None => {
                            create_workspace(&repo, &ref_name, &agent_id, tick, lease_ttl, &workspace_dir, &mut store)?
                        }
                    };
                    to_json_value(&manifest)
                }
                WorkspaceSubcommand::Flush {
                    workspace_id,
                    workspace_dir,
                    message,
                    now_tick,
                } => {
                    let tick = resolve_explicit_tick(now_tick, default_now_epoch_secs, "workspace flush --now-tick")?;
                    let receipt = flush_workspace(&workspace_id, &workspace_dir, &message, tick, &mut store)?;
                    to_json_value(&receipt)
                }
                WorkspaceSubcommand::Reap { now_tick } => {
                    let tick = resolve_explicit_tick(now_tick, default_now_epoch_secs, "workspace reap --now-tick")?;
                    let receipt = reap_workspaces(tick, &mut store)?;
                    to_json_value(&receipt)
                }
            }
        }
        VcsSubcommand::Cob { action } => match action {
            CobSubcommand::Put {
                repo,
                cob_type,
                object_id,
                actor_id,
                expected_epoch,
                payload_json,
            } => {
                let mut store = AspenVcsStore::open(&store_dir)?;
                let payload_digest = VcsDigest::of_bytes(payload_json.as_bytes());
                let receipt = store.apply_command(VcsCommand::UpsertCob {
                    repo,
                    cob_type,
                    object_id,
                    actor_id,
                    expected_epoch,
                    payload_digest,
                    payload_json,
                })?;
                to_json_value(&receipt)
            }
            CobSubcommand::List { repo, cob_type } => {
                let store = AspenVcsStore::open_read_only(&store_dir)?;
                let cobs = store.state().list_cobs(&repo, cob_type.as_deref());
                Ok(serde_json::json!({
                    "schema": "aspen.vcs.cob-list.v1",
                    "repo": repo,
                    "cobs": cobs,
                }))
            }
        },
        VcsSubcommand::MigrateFleet { specs } => {
            let mut store = AspenVcsStore::open(&store_dir)?;
            let mut parsed = Vec::with_capacity(specs.len());
            for spec in specs {
                let Some((repo_name, path_str)) = spec.split_once('=') else {
                    return Err(VcsStoreError::InvalidData {
                        context: "migrate-fleet --spec".to_string(),
                        message: format!("expected `<repo_name>=<git_dir>`, got `{spec}`"),
                    });
                };
                parsed.push((repo_name.to_string(), PathBuf::from(path_str)));
            }
            let receipt = migrate_fleet(&parsed, &mut store)?;
            to_json_value(&receipt)
        }
    }
}

fn build_optional_proof_bundle(
    cairn_receipt: Option<&str>,
    octet_receipt: Option<&str>,
    valence_receipt: Option<&str>,
    ucan_grant: Option<&str>,
    se_approval: Option<&str>,
) -> Result<Option<ProofCarryingMergeBundle>, VcsStoreError> {
    let any_present = cairn_receipt.is_some()
        || octet_receipt.is_some()
        || valence_receipt.is_some()
        || ucan_grant.is_some()
        || se_approval.is_some();
    if !any_present {
        return Ok(None);
    }
    let (Some(cairn), Some(octet), Some(ucan)) = (cairn_receipt, octet_receipt, ucan_grant) else {
        return Err(VcsStoreError::InvalidData {
            context: "proof bundle flags".to_string(),
            message: "proof bundle requires --cairn-receipt, --octet-receipt, and --ucan-grant".to_string(),
        });
    };
    Ok(Some(ProofCarryingMergeBundle {
        cairn_receipt_blake3: VcsDigest::parse(cairn)?,
        octet_receipt_blake3: VcsDigest::parse(octet)?,
        valence_receipt_blake3: valence_receipt.map(VcsDigest::parse).transpose()?,
        ucan_grant_digest: VcsDigest::parse(ucan)?,
        se_approval_digest: se_approval.map(VcsDigest::parse).transpose()?,
    }))
}

fn to_json_value<T: serde::Serialize>(value: &T) -> Result<serde_json::Value, VcsStoreError> {
    serde_json::to_value(value).map_err(|err| VcsStoreError::InvalidData {
        context: "serialize JSON output".to_string(),
        message: err.to_string(),
    })
}

fn resolve_explicit_tick(
    flag_value: Option<u64>,
    default_now_epoch_secs: Option<u64>,
    flag_context: &str,
) -> Result<u64, VcsStoreError> {
    flag_value.or(default_now_epoch_secs).ok_or_else(|| VcsStoreError::InvalidData {
        context: flag_context.to_string(),
        message: format!("explicit {flag_context} (or injected clock) is required; ambient wall clock is disabled"),
    })
}
