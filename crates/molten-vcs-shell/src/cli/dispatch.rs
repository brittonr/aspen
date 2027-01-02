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
            eprintln!("{}", serde_json::json!({ "error": err.to_string() }));
            std::process::ExitCode::FAILURE
        }
    }
}

/// Executes parsed [`super::RootArgs`] and returns the structured JSON response.
///
/// Subcommands that record timestamps or lease ticks require an explicit CLI flag unless invoked
/// through [`execute_args_with_clock`]; no ambient wall clock is consulted.
pub fn execute_args(args: super::RootArgs) -> Result<serde_json::Value, crate::store::RepositoryStoreError> {
    execute_args_with_clock(args, None)
}

/// Executes parsed [`super::RootArgs`] using an explicit injected fallback epoch timestamp when a
/// subcommand's `--timestamp-epoch` or `--now-tick` flag is omitted.
pub fn execute_args_with_clock(
    args: super::RootArgs,
    default_now_epoch_secs: Option<u64>,
) -> Result<serde_json::Value, crate::store::RepositoryStoreError> {
    let Some(store_dir) = args.store_dir else {
        return Err(crate::store::RepositoryStoreError::InvalidData {
            context: "CLI arguments".to_string(),
            message: "--store-dir (or ASPEN_VCS_STORE_DIR) is required".to_string(),
        });
    };
    let result = match args.command {
        super::RepositorySubcommand::Init => {
            super::spec::to_json_value(&crate::store::AspenRepositoryStore::open(&store_dir)?.status())
        }
        super::RepositorySubcommand::Status => {
            super::spec::to_json_value(&crate::store::AspenRepositoryStore::open_read_only(&store_dir)?.status())
        }
        super::RepositorySubcommand::ImportGit { repo, git_dir } => {
            let mut store = crate::store::AspenRepositoryStore::open(&store_dir)?;
            super::spec::to_json_value(&crate::git_bridge::import_git_repo(&repo, &git_dir, &mut store)?)
        }
        super::RepositorySubcommand::ExportTree {
            repo,
            ref_name,
            target_dir,
        } => {
            let store = crate::store::AspenRepositoryStore::open_read_only(&store_dir)?;
            super::spec::to_json_value(&crate::git_bridge::export_git_ref(
                molten_vcs_core::RefKey {
                    repo: &repo,
                    ref_name: &ref_name,
                },
                &target_dir,
                &store,
            )?)
        }
        cmd @ super::RepositorySubcommand::AdvanceRef { .. } => run_advance_ref(&store_dir, cmd),
        cmd @ super::RepositorySubcommand::JjSync { .. } => run_jj_sync(&store_dir, cmd, default_now_epoch_secs),
        super::RepositorySubcommand::JjHeads { repo } => {
            let store = crate::store::AspenRepositoryStore::open_read_only(&store_dir)?;
            Ok(serde_json::json!({
                "schema": "aspen.vcs.jj-heads.v1",
                "repo": repo,
                "op_heads": store.state().jj_op_heads(&repo),
            }))
        }
        super::RepositorySubcommand::Workspace { action } => {
            run_workspace_action(&store_dir, action, default_now_epoch_secs)
        }
        super::RepositorySubcommand::Cob { action } => run_cob_action(&store_dir, action),
        super::RepositorySubcommand::MigrateFleet { specs } => run_migrate_fleet(&store_dir, specs),
    }?;
    debug_assert!(!store_dir.as_os_str().is_empty());
    debug_assert!(!result.is_null());
    Ok(result)
}

fn run_jj_sync(
    store_dir: &std::path::Path,
    cmd: super::RepositorySubcommand,
    default_now_epoch_secs: Option<u64>,
) -> Result<serde_json::Value, crate::store::RepositoryStoreError> {
    let super::RepositorySubcommand::JjSync {
        repo,
        repo_dir,
        origin_node,
        timestamp_epoch,
    } = cmd
    else {
        return Err(crate::store::RepositoryStoreError::InvalidData {
            context: "CLI dispatch".to_string(),
            message: "expected JjSync subcommand".to_string(),
        });
    };
    let mut store = crate::store::AspenRepositoryStore::open(store_dir)?;
    let ts = super::spec::resolve_explicit_tick(timestamp_epoch, default_now_epoch_secs, "jj-sync --timestamp-epoch")?;
    let json = super::spec::to_json_value(&crate::jj_bridge::sync_jj_repo(
        &crate::jj_bridge::JjSyncRequest {
            repo_name: &repo,
            repo_dir: &repo_dir,
            origin_node: &origin_node,
            timestamp_epoch: ts,
        },
        &mut store,
    )?)?;
    debug_assert!(!store_dir.as_os_str().is_empty());
    debug_assert!(!json.is_null());
    Ok(json)
}

fn run_advance_ref(
    store_dir: &std::path::Path,
    cmd: super::RepositorySubcommand,
) -> Result<serde_json::Value, crate::store::RepositoryStoreError> {
    let super::RepositorySubcommand::AdvanceRef {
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
        return Err(crate::store::RepositoryStoreError::InvalidData {
            context: "advance-ref dispatch".to_string(),
            message: "expected AdvanceRef subcommand".to_string(),
        });
    };
    let req = super::spec::AdvanceRefRequest {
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
    let mut store = crate::store::AspenRepositoryStore::open(store_dir)?;
    let expected_old = req.expected_old.as_deref().map(molten_vcs_core::ContentDigest::parse).transpose()?;
    let new_commit = molten_vcs_core::ContentDigest::parse(&req.new_commit)?;
    let proof_bundle = super::spec::build_optional_proof_bundle(&req)?;
    let receipt = store.apply_command(molten_vcs_core::RepositoryCommand::AdvanceRef {
        repo: req.repo,
        ref_name: req.ref_name,
        expected_old,
        new_commit,
        proof_bundle,
        allow_force: req.allow_force,
        touched_paths: req.touched_paths,
    })?;
    let json = super::spec::to_json_value(&receipt)?;
    debug_assert!(!store_dir.as_os_str().is_empty());
    debug_assert!(!json.is_null());
    Ok(json)
}

fn run_workspace_action(
    store_dir: &std::path::Path,
    action: super::WorkspaceSubcommand,
    default_now_epoch_secs: Option<u64>,
) -> Result<serde_json::Value, crate::store::RepositoryStoreError> {
    let mut store = crate::store::AspenRepositoryStore::open(store_dir)?;
    let json = match action {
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
            super::spec::to_json_value(&manifest)?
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
                &crate::workspace::FlushWorkspaceRequest {
                    workspace_id: &workspace_id,
                    workspace_dir: &workspace_dir,
                    commit_msg: &message,
                    now_tick: tick,
                },
                &mut store,
            )?)?
        }
        super::WorkspaceSubcommand::Reap { now_tick } => {
            let tick =
                super::spec::resolve_explicit_tick(now_tick, default_now_epoch_secs, "workspace reap --now-tick")?;
            super::spec::to_json_value(&crate::workspace::reap_workspaces(tick, &mut store)?)?
        }
    };
    debug_assert!(!store_dir.as_os_str().is_empty());
    debug_assert!(!json.is_null());
    Ok(json)
}

fn run_cob_action(
    store_dir: &std::path::Path,
    action: super::CobSubcommand,
) -> Result<serde_json::Value, crate::store::RepositoryStoreError> {
    match action {
        super::CobSubcommand::Put {
            repo,
            cob_type,
            object_id,
            actor_id,
            expected_epoch,
            payload_json,
        } => {
            let mut store = crate::store::AspenRepositoryStore::open(store_dir)?;
            let payload_digest = molten_vcs_core::ContentDigest::of_bytes(payload_json.as_bytes());
            let receipt = store.apply_command(molten_vcs_core::RepositoryCommand::UpsertCob {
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
            let store = crate::store::AspenRepositoryStore::open_read_only(store_dir)?;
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
) -> Result<serde_json::Value, crate::store::RepositoryStoreError> {
    let mut store = crate::store::AspenRepositoryStore::open(store_dir)?;
    let parsed = specs
        .iter()
        .map(|spec| {
            let Some((repo_name, path_str)) = spec.split_once('=') else {
                return Err(crate::store::RepositoryStoreError::InvalidData {
                    context: "migrate-fleet --spec".to_string(),
                    message: format!("expected `<repo_name>=<git_dir>`, got `{spec}`"),
                });
            };
            Ok((repo_name.to_string(), std::path::PathBuf::from(path_str)))
        })
        .collect::<Result<Vec<_>, _>>()?;
    super::spec::to_json_value(&crate::git_bridge::migrate_fleet(&parsed, &mut store)?)
}
