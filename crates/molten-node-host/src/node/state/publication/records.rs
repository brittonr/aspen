//! `DirectoryRoot` record publication and removal. Publications report a permission-denied open of
//! their lock, stage or leaf as the typed failure `DirectoryRoot::write` reports for its failed
//! open, and a removal synchronizes its directory like a publication.

/// Replaces a node-state file within the node-state size bound, without following a symlink leaf;
/// see `publish_staged`.
// r[impl molten.consensus.coordination_stop_publication]
pub(in super::super) fn replace_regular_file(
    dir: &cap_std::fs::Dir,
    path: &std::path::Path,
    bytes: &[u8],
) -> crate::error::Result<()> {
    super::super::filesystem::validate_write_size(bytes, super::super::MAX_NODE_STATE_FILE_BYTES)?;
    super::publish_staged(dir, path, bytes, options(super::Replacement::Replace), typed_open_failure)
}

/// Creates a node-state file within the node-state size bound through a synchronized stage linked
/// onto the leaf, never replacing an existing leaf; see `publish_staged`.
// r[impl molten.node.restart_record_publication]
pub(in super::super) fn publish_new_regular_file(
    dir: &cap_std::fs::Dir,
    path: &std::path::Path,
    bytes: &[u8],
) -> crate::error::Result<()> {
    super::super::filesystem::validate_write_size(bytes, super::super::MAX_NODE_STATE_FILE_BYTES)?;
    super::publish_staged(dir, path, bytes, options(super::Replacement::NoReplace), typed_open_failure)
}

/// Removes a regular file and synchronizes its directory, so a crash cannot bring the file back
/// beside records published after its removal.
// r[impl molten.node.restart_record_publication]
pub(in super::super) fn remove_settled_file(
    dir: &cap_std::fs::Dir,
    path: &std::path::Path,
) -> crate::error::Result<()> {
    super::super::filesystem::remove_regular_file(dir, path)?;
    let (parent, _leaf) = super::super::filesystem::open_parent(dir, path, false)?;
    super::sync_directory(&parent)
}

fn options(replacement: super::Replacement) -> super::PublishOptions {
    super::PublishOptions {
        unix_mode: None,
        replacement,
        stale_stages: super::StaleStages::Sweep,
    }
}

/// A permission-denied open reported as `NodeStateWriteOpenDenied` naming the record's node-state
/// path, as `DirectoryRoot::write` reports its failed open, so a storage fault on a published
/// record keeps its typed contract (`node status` maps it to `NodeStatusHealthOpenDenied`).
// r[impl molten.testing.nixos_vm_fault_injection.storage_state_faults]
fn typed_open_failure(path: &std::path::Path, error: std::io::Error) -> crate::error::Failure {
    match error.raw_os_error() {
        Some(errno) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            crate::error::Failure::NodeStateWriteOpenDenied {
                path: path.display().to_string(),
                errno,
            }
        }
        _ => crate::error::Failure::from(error),
    }
}
