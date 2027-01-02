//! Strictly read-only `molten status` / `aspen status` operator command backed by
//! [`molten::delegation::NodeStateView`].
//!
//! Never creates directories, lockfiles, or receipts inside `state_root` and succeeds against
//! read-only (`0o555`) state roots.
// r[impl molten.operator_workflow.consolidated_cli_and_readonly_status]

/// CLI arguments for strictly read-only `molten status`.
#[derive(Debug, clap::Args)]
pub(crate) struct StatusArgs {
    /// Node state root directory to inspect strictly read-only.
    #[arg(long)]
    pub(crate) state_root: std::path::PathBuf,
    /// Emit structured JSON summary instead of human-readable status line.
    #[arg(long)]
    pub(crate) json: bool,
}

/// Deterministic read-only status snapshot constructed exclusively from [`NodeStateView`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ReadonlyNodeStatus {
    pub state_root: String,
    pub lifecycle: String,
    pub has_config: bool,
    pub has_startup_receipt: bool,
    pub has_shutdown_receipt: bool,
    pub present_namespaces: Vec<String>,
    pub namespace_entry_counts: std::collections::BTreeMap<String, u64>,
}

/// Inspect `state_root` strictly read-only using [`NodeStateView`], performing zero writes.
///
/// # Errors
/// Returns a [`molten::failures::Failure`] if `state_root` does not exist, is a symlink, or cannot
/// be opened read-only.
// r[impl molten.operator_workflow.consolidated_cli_and_readonly_status]
pub fn inspect_node_status_readonly(state_root: &std::path::Path) -> molten::failures::Result<ReadonlyNodeStatus> {
    let view = molten::delegation::NodeStateView::open_existing(state_root)?;
    let summary = view.inspect_summary()?;
    let lifecycle = if summary.has_startup_receipt && !summary.has_shutdown_receipt {
        String::from("running")
    } else if summary.has_shutdown_receipt {
        String::from("stopped")
    } else if summary.has_config || !summary.present_namespaces.is_empty() {
        String::from("initialized")
    } else {
        String::from("empty")
    };
    let present_namespaces = summary.present_namespaces.iter().map(|kind| String::from(kind.as_str())).collect();
    debug_assert!(!lifecycle.is_empty());
    debug_assert!(state_root.exists());
    Ok(ReadonlyNodeStatus {
        state_root: state_root.display().to_string(),
        lifecycle,
        has_config: summary.has_config,
        has_startup_receipt: summary.has_startup_receipt,
        has_shutdown_receipt: summary.has_shutdown_receipt,
        present_namespaces,
        namespace_entry_counts: summary.namespace_entry_counts,
    })
}

pub(crate) fn run(args: StatusArgs) -> molten::failures::Result<()> {
    let snapshot = inspect_node_status_readonly(&args.state_root)?;
    if args.json {
        let text = serde_json::to_string_pretty(&snapshot)
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        println!("{text}");
    } else {
        println!(
            "status={} read_only=true namespaces={} startup_receipt={} shutdown_receipt={} state_root={}",
            snapshot.lifecycle,
            snapshot.present_namespaces.len(),
            snapshot.has_startup_receipt,
            snapshot.has_shutdown_receipt,
            snapshot.state_root
        );
    }
    Ok(())
}
