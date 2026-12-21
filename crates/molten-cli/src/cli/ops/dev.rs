//! Progressive local developer workflow commands (`molten dev up`).

#[derive(Debug, clap::Subcommand)]
pub(crate) enum DevCommand {
    /// Bootstrap and start a local development Aspen cluster in one command.
    Up(DevUp),
}

#[derive(Debug, clap::Args)]
pub(crate) struct DevUp {
    /// Directory where the local dev cluster state will be initialized.
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    /// Node identifiers to provision (defaults to a single `dev-1` node).
    #[arg(long = "node")]
    pub(crate) nodes: Vec<String>,
    /// Reset existing dev cluster state before initializing.
    #[arg(long)]
    pub(crate) force: bool,
    /// Emit JSON summary instead of human-readable lines.
    #[arg(long)]
    pub(crate) json: bool,
}

pub(crate) fn run(command: DevCommand) -> molten::failures::Result<()> {
    match command {
        DevCommand::Up(input) => dev_up(input),
    }
}

fn dev_up(input: DevUp) -> molten::failures::Result<()> {
    let nodes = if input.nodes.is_empty() {
        vec![String::from("dev-1")]
    } else {
        input.nodes
    };
    let plan = molten::cluster::plan(&input.state_root, &nodes)?;
    let manifest_path = molten::cluster::manifest_path(&plan.state_root);

    if input.force {
        for node in &plan.nodes {
            if node.state_root.exists() {
                std::fs::remove_dir_all(&node.state_root).map_err(molten::failures::Failure::from)?;
            }
        }
    }

    let mut summaries = Vec::with_capacity(plan.nodes.len());
    for node in &plan.nodes {
        let lifecycle = molten::daemon_core::inspect_node_lifecycle_state(&node.state_root);
        let initialized = if lifecycle == molten::daemon_core::NodeLifecycleState::Empty {
            let _init = molten::daemon_core::init_local(&molten::daemon_core::InitInput {
                state_root: &node.state_root,
                node_id: &node.node_id,
            })?;
            true
        } else {
            false
        };

        let status = match molten::daemon_core::status_local(&molten::daemon_core::StatusInput {
            state_root: &node.state_root,
        }) {
            Ok(existing) if existing.status == "running" => existing.status,
            Ok(_) | Err(_) => {
                let _run = molten::daemon_core::run_local(&molten::daemon_core::RunInput {
                    state_root: &node.state_root,
                })?;
                String::from("running")
            }
        };

        summaries.push(serde_json::json!({
            "node_id": node.node_id,
            "state_root": node.state_root.display().to_string(),
            "initialized": initialized,
            "status": status,
        }));
    }

    if input.force || !manifest_path.exists() {
        std::fs::create_dir_all(&plan.state_root).map_err(molten::failures::Failure::from)?;
        std::fs::write(&manifest_path, molten::cluster::render_manifest(&plan))
            .map_err(molten::failures::Failure::from)?;
    }

    if input.json {
        let payload = serde_json::json!({
            "state_root": plan.state_root.display().to_string(),
            "nodes": summaries,
        });
        let text = serde_json::to_string_pretty(&payload)
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        println!("{text}");
    } else {
        println!("dev up ok nodes={} state_root={}", plan.nodes.len(), plan.state_root.display());
        for node in &plan.nodes {
            println!("  node={} status=running state_root={}", node.node_id, node.state_root.display());
        }
    }
    Ok(())
}
