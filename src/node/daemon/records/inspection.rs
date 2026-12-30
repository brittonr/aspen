//! Read-only node lifecycle state inspection.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeLifecycleFiles {
    pub has_config: bool,
    pub has_identity_receipt: bool,
    pub has_startup: bool,
    pub has_shutdown: bool,
    pub has_active_lock: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeLifecycleState {
    Empty,
    Initialized,
    Running,
    Stopped,
    Inconsistent,
}

pub fn inspect_node_lifecycle_state(state_root: &std::path::Path) -> NodeLifecycleState {
    let Ok(root) = crate::node_state::DirectoryRoot::open_existing(state_root) else {
        return NodeLifecycleState::Empty;
    };
    inspect_node_lifecycle_state_with_root(&root).unwrap_or(NodeLifecycleState::Inconsistent)
}

pub fn inspect_node_lifecycle_state_with_root(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<NodeLifecycleState> {
    Ok(node_lifecycle_state(&node_lifecycle_files_with_root(root)?))
}

pub fn node_lifecycle_files(state_root: &std::path::Path) -> NodeLifecycleFiles {
    let Ok(root) = crate::node_state::DirectoryRoot::open_existing(state_root) else {
        return NodeLifecycleFiles {
            has_config: false,
            has_identity_receipt: false,
            has_startup: false,
            has_shutdown: false,
            has_active_lock: false,
        };
    };
    node_lifecycle_files_with_root(&root).unwrap_or(NodeLifecycleFiles {
        has_config: true,
        has_identity_receipt: false,
        has_startup: false,
        has_shutdown: false,
        has_active_lock: true,
    })
}

pub fn node_lifecycle_files_with_root(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<NodeLifecycleFiles> {
    Ok(NodeLifecycleFiles {
        has_config: root.try_exists(&super::super::state::storage::fixed_node_path(
            super::super::vocabulary::settings::CONFIG_FILE,
        )?)?,
        has_identity_receipt: root.try_exists(&super::super::state::storage::fixed_node_path(
            super::super::vocabulary::settings::IDENTITY_RECEIPT_FILE,
        )?)?,
        has_startup: root.try_exists(&super::super::state::storage::fixed_node_path(
            super::super::vocabulary::settings::STARTUP_FILE,
        )?)?,
        has_shutdown: root.try_exists(&super::super::state::storage::fixed_node_path(
            super::super::vocabulary::settings::SHUTDOWN_FILE,
        )?)?,
        has_active_lock: root.try_exists(&super::super::state::storage::fixed_node_path(
            super::super::vocabulary::settings::CONTROL_LOCK_FILE,
        )?)?,
    })
}

pub fn node_lifecycle_state(files: &NodeLifecycleFiles) -> NodeLifecycleState {
    if !files.has_config
        && !files.has_identity_receipt
        && !files.has_startup
        && !files.has_shutdown
        && !files.has_active_lock
    {
        return NodeLifecycleState::Empty;
    }
    if files.has_config
        && files.has_identity_receipt
        && !files.has_startup
        && !files.has_shutdown
        && !files.has_active_lock
    {
        return NodeLifecycleState::Initialized;
    }
    if files.has_config
        && files.has_identity_receipt
        && files.has_startup
        && !files.has_shutdown
        && files.has_active_lock
    {
        return NodeLifecycleState::Running;
    }
    if files.has_config
        && files.has_identity_receipt
        && files.has_startup
        && files.has_shutdown
        && !files.has_active_lock
    {
        return NodeLifecycleState::Stopped;
    }
    NodeLifecycleState::Inconsistent
}

/// Restart admission. Returns the unclean-run classification ref when `classify` recovered a run
/// that has a startup but no clean shutdown receipt; `deny` refuses that run unchanged.
pub(in super::super) fn verify_restart_state(
    root: &crate::node_state::DirectoryRoot,
    unclean_restart: super::super::vocabulary::requests::UncleanRestart,
    classifier_binding_ref: &str,
) -> crate::failures::Result<Option<String>> {
    let startup_path = super::super::state::storage::fixed_node_path(super::super::vocabulary::settings::STARTUP_FILE)?;
    if !root.try_exists(&startup_path)? {
        return Ok(None);
    }
    let shutdown_path =
        super::super::state::storage::fixed_node_path(super::super::vocabulary::settings::SHUTDOWN_FILE)?;
    if !root.try_exists(&shutdown_path)? {
        // r[impl molten.node.unclean_run_classification]
        // r[impl molten.node.unclean_run_classification_v2]
        return match unclean_restart {
            super::super::vocabulary::requests::UncleanRestart::Deny => {
                Err(super::super::lifecycle::recovery::unclean_restart_denial())
            }
            super::super::vocabulary::requests::UncleanRestart::Classify => {
                super::super::lifecycle::recovery::classify_unclean_run(root, classifier_binding_ref).map(Some)
            }
            super::super::vocabulary::requests::UncleanRestart::ClassifyV2 => {
                super::super::lifecycle::recovery_v2::classify_unclean_run_v2(root, classifier_binding_ref).map(Some)
            }
        };
    }
    verify_clean_restart(root, &startup_path, &shutdown_path)?;
    Ok(None)
}

fn verify_clean_restart(
    root: &crate::node_state::DirectoryRoot,
    startup_path: &crate::node_state::RelativePath,
    shutdown_path: &crate::node_state::RelativePath,
) -> crate::failures::Result<()> {
    let startup_value = super::super::state::storage::read_preserves(root, startup_path)?;
    let startup = crate::kernel::parse_node_startup_receipt(&startup_value)?;
    if !super::super::state::tracking::completed_node_run_is_stopped(root, &startup.receipt_ref)? {
        return Err(crate::failures::Failure::invalid_harness(
            "node restart has unresolved current-run shutdown observations",
        ));
    }
    let shutdown_ref =
        crate::codec::canonical_hash(&super::super::state::storage::read_preserves(root, shutdown_path)?)?;
    let head_refs = vec![startup.receipt_ref.clone()];
    let health_value =
        crate::kernel::node_restart_health_receipt_value(&crate::kernel::RestartHealthReceiptValueInput {
            startup_receipt: &startup,
            shutdown_receipt_ref: Some(&shutdown_ref),
            index_receipt_refs: &super::super::state::storage::index_receipt_refs(root)?,
            head_refs: &head_refs,
            open_job_refs: &[],
            diagnostics: &[],
        })?;
    let health = crate::kernel::parse_node_health_receipt(&health_value)?;
    super::super::state::storage::publish_preserves(
        root,
        &super::super::state::storage::fixed_node_path(super::super::vocabulary::settings::HEALTH_FILE)?,
        &health_value,
    )?;
    if health.decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "node daemon restart recovery denied receipt={}",
            health.receipt_ref
        )));
    }
    root.remove_regular_file(shutdown_path)
}
