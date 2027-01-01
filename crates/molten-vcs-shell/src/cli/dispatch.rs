//! Subcommand execution and JSON rendering for `aspen-vcs`.

/// Executes the CLI and writes JSON output to stdout or structured error JSON to stderr.
pub fn run_entrypoint() -> std::process::ExitCode {
    let args = <super::RootArgs as clap::Parser>::parse();
    match execute_args(args) {
        Ok(value) => match serde_json::to_string_pretty(&value) {
            Ok(rendered) => {
                println!("{rendered}");
                std::process::ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("{{\"error\":\"failed to serialize CLI JSON output: {err}\"}}");
                std::process::ExitCode::FAILURE
            }
        },
        Err(err) => {
            let err_json = serde_json::json!({ "error": err.to_string() });
            eprintln!("{err_json}");
            std::process::ExitCode::FAILURE
        }
    }
}

/// Executes parsed [`super::RootArgs`] and returns the structured JSON response.
///
/// Subcommands that record timestamps or lease ticks require an explicit CLI flag unless invoked
/// through [`execute_args_with_clock`]; no ambient wall clock is consulted.
pub fn execute_args(args: super::RootArgs) -> Result<serde_json::Value, crate::store::VcsStoreError> {
    execute_args_with_clock(args, None)
}

/// Executes parsed [`super::RootArgs`] using an explicit injected fallback epoch timestamp when a
/// subcommand's `--timestamp-epoch` or `--now-tick` flag is omitted.
pub fn execute_args_with_clock(
    args: super::RootArgs,
    default_now_epoch_secs: Option<u64>,
) -> Result<serde_json::Value, crate::store::VcsStoreError> {
    let Some(store_dir) = args.store_dir else {
        return Err(crate::store::VcsStoreError::InvalidData {
            context: "CLI arguments".to_string(),
            message: "--store-dir (or ASPEN_VCS_STORE_DIR) is required".to_string(),
        });
    };
    match args.command {
        super::VcsSubcommand::Init => {
            super::spec::to_json_value(&crate::store::AspenVcsStore::open(&store_dir)?.status())
        }
        super::VcsSubcommand::Status => {
            super::spec::to_json_value(&crate::store::AspenVcsStore::open_read_only(&store_dir)?.status())
        }
        super::VcsSubcommand::ImportGit { repo, git_dir } => {
            let mut store = crate::store::AspenVcsStore::open(&store_dir)?;
            super::spec::to_json_value(&crate::git_bridge::import_git_repo(&repo, &git_dir, &mut store)?)
        }
        super::VcsSubcommand::ExportTree {
            repo,
            ref_name,
            target_dir,
        } => {
            let store = crate::store::AspenVcsStore::open_read_only(&store_dir)?;
            super::spec::to_json_value(&crate::git_bridge::export_git_ref(&repo, &ref_name, &target_dir, &store)?)
        }
        cmd @ super::VcsSubcommand::AdvanceRef { .. } => run_advance_ref(&store_dir, cmd),
        super::VcsSubcommand::JjSync {
            repo,
            repo_dir,
            origin_node,
            timestamp_epoch,
        } => {
            let mut store = crate::store::AspenVcsStore::open(&store_dir)?;
            let ts = super::spec::resolve_explicit_tick(
                timestamp_epoch,
                default_now_epoch_secs,
                "jj-sync --timestamp-epoch",
            )?;
            super::spec::to_json_value(&crate::jj_bridge::sync_jj_repo(&repo, &repo_dir, &origin_node, ts, &mut store)?)
        }
        super::VcsSubcommand::JjHeads { repo } => {
            let store = crate::store::AspenVcsStore::open_read_only(&store_dir)?;
            Ok(serde_json::json!({
                "schema": "aspen.vcs.jj-heads.v1",
                "repo": repo,
                "op_heads": store.state().jj_op_heads(&repo),
            }))
        }
        super::VcsSubcommand::Workspace { action } => run_workspace_action(&store_dir, action, default_now_epoch_secs),
        super::VcsSubcommand::Cob { action } => run_cob_action(&store_dir, action),
        super::VcsSubcommand::MigrateFleet { specs } => run_migrate_fleet(&store_dir, specs),
    }
}

struct AdvanceRefRequest {
    repo: String,
    ref_name: String,
    expected_old: Option<String>,
    new_commit: String,
    cairn_receipt: Option<String>,
    octet_receipt: Option<String>,
    valence_receipt: Option<String>,
    ucan_grant: Option<String>,
    se_approval: Option<String>,
    allow_force: bool,
    touched_paths: Vec<String>,
}

fn run_advance_ref(
    store_dir: &std::path::Path,
    cmd: super::VcsSubcommand,
) -> Result<serde_json::Value, crate::store::VcsStoreError> {
    let super::VcsSubcommand::AdvanceRef {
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
    } = cmd
    else {
        return Err(crate::store::VcsStoreError::InvalidData {
            context: "advance-ref dispatch".to_string(),
            message: "expected AdvanceRef subcommand".to_string(),
        });
    };
    let req = AdvanceRefRequest {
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
    };
    let mut store = crate::store::AspenVcsStore::open(store_dir)?;
    let expected_old = req.expected_old.as_deref().map(molten_vcs_core::VcsDigest::parse).transpose()?;
    let new_commit = molten_vcs_core::VcsDigest::parse(&req.new_commit)?;
    let proof_bundle = build_optional_proof_bundle(&req)?;
    let receipt = store.apply_command(molten_vcs_core::VcsCommand::AdvanceRef {
        repo: req.repo,
        ref_name: req.ref_name,
        expected_old,
        new_commit,
        proof_bundle,
        allow_force: req.allow_force,
        touched_paths: req.touched_paths,
    })?;
    super::spec::to_json_value(&receipt)
}

fn run_workspace_action(
    store_dir: &std::path::Path,
    action: super::WorkspaceSubcommand,
    default_now_epoch_secs: Option<u64>,
) -> Result<serde_json::Value, crate::store::VcsStoreError> {
    let mut store = crate::store::AspenVcsStore::open(store_dir)?;
    match action {
        super::WorkspaceSubcommand::Create {
            workspace_id,
            repo,
            ref_name,
            agent_id,
            now_tick,
            lease_ttl,
            workspace_dir,
        } => {
            let tick =
                super::spec::resolve_explicit_tick(now_tick, default_now_epoch_secs, "workspace create --now-tick")?;
            let request = crate::workspace::LeaseProvisionRequest {
                repo_name: &repo,
                ref_name: &ref_name,
                agent_id: &agent_id,
                now_tick: tick,
                lease_ttl_ticks: lease_ttl,
                dir: &workspace_dir,
            };
            let manifest = match workspace_id {
                Some(id) => crate::workspace::create_workspace_with_id(&id, &request, &mut store)?,
                None => crate::workspace::create_workspace(&request, &mut store)?,
            };
            super::spec::to_json_value(&manifest)
        }
        super::WorkspaceSubcommand::Flush {
            workspace_id,
            workspace_dir,
            message,
            now_tick,
        } => {
            let tick =
                super::spec::resolve_explicit_tick(now_tick, default_now_epoch_secs, "workspace flush --now-tick")?;
            super::spec::to_json_value(&crate::workspace::flush_workspace(
                &workspace_id,
                &workspace_dir,
                &message,
                tick,
                &mut store,
            )?)
        }
        super::WorkspaceSubcommand::Reap { now_tick } => {
            let tick =
                super::spec::resolve_explicit_tick(now_tick, default_now_epoch_secs, "workspace reap --now-tick")?;
            super::spec::to_json_value(&crate::workspace::reap_workspaces(tick, &mut store)?)
        }
    }
}

fn run_cob_action(
    store_dir: &std::path::Path,
    action: super::CobSubcommand,
) -> Result<serde_json::Value, crate::store::VcsStoreError> {
    match action {
        super::CobSubcommand::Put {
            repo,
            cob_type,
            object_id,
            actor_id,
            expected_epoch,
            payload_json,
        } => {
            let mut store = crate::store::AspenVcsStore::open(store_dir)?;
            let payload_digest = molten_vcs_core::VcsDigest::of_bytes(payload_json.as_bytes());
            let receipt = store.apply_command(molten_vcs_core::VcsCommand::UpsertCob {
                repo,
                cob_type,
                object_id,
                actor_id,
                expected_epoch,
                payload_digest,
                payload_json,
            })?;
            super::spec::to_json_value(&receipt)
        }
        super::CobSubcommand::List { repo, cob_type } => {
            let store = crate::store::AspenVcsStore::open_read_only(store_dir)?;
            let cobs = store.state().list_cobs(&repo, cob_type.as_deref());
            Ok(serde_json::json!({
                "schema": "aspen.vcs.cob-list.v1",
                "repo": repo,
                "cobs": cobs,
            }))
        }
    }
}

fn run_migrate_fleet(
    store_dir: &std::path::Path,
    specs: Vec<String>,
) -> Result<serde_json::Value, crate::store::VcsStoreError> {
    let mut store = crate::store::AspenVcsStore::open(store_dir)?;
    let parsed = specs
        .iter()
        .map(|spec| {
            let Some((repo_name, path_str)) = spec.split_once('=') else {
                return Err(crate::store::VcsStoreError::InvalidData {
                    context: "migrate-fleet --spec".to_string(),
                    message: format!("expected `<repo_name>=<git_dir>`, got `{spec}`"),
                });
            };
            Ok((repo_name.to_string(), std::path::PathBuf::from(path_str)))
        })
        .collect::<Result<Vec<_>, _>>()?;
    super::spec::to_json_value(&crate::git_bridge::migrate_fleet(&parsed, &mut store)?)
}

fn build_optional_proof_bundle(
    req: &AdvanceRefRequest,
) -> Result<Option<molten_vcs_core::ProofCarryingMergeBundle>, crate::store::VcsStoreError> {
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
        return Err(crate::store::VcsStoreError::InvalidData {
            context: "proof bundle flags".to_string(),
            message: "proof bundle requires --cairn-receipt, --octet-receipt, and --ucan-grant".to_string(),
        });
    };
    Ok(Some(molten_vcs_core::ProofCarryingMergeBundle {
        cairn_receipt_blake3: molten_vcs_core::VcsDigest::parse(cairn)?,
        octet_receipt_blake3: molten_vcs_core::VcsDigest::parse(octet)?,
        valence_receipt_blake3: req.valence_receipt.as_deref().map(molten_vcs_core::VcsDigest::parse).transpose()?,
        ucan_grant_digest: molten_vcs_core::VcsDigest::parse(ucan)?,
        se_approval_digest: req.se_approval.as_deref().map(molten_vcs_core::VcsDigest::parse).transpose()?,
    }))
}
