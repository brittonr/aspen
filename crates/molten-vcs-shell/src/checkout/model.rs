//! Data types and constants for copy-on-write agent workspaces.

/// Manifest file written inside materialized workspaces (excluded from overlay scans).
pub const WORKSPACE_MANIFEST_FILENAME: &str = ".aspen-workspace.json";
/// Maximum size in bytes of `.aspen-workspace.json` (64 KiB).
pub const MAX_WORKSPACE_MANIFEST_BYTES: usize = 64 * 1024;

/// Durable manifest recorded inside a materialized agent workspace.
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct WorkspaceManifest {
    pub schema: String,
    pub workspace_id: String,
    pub repo: String,
    pub base_ref: String,
    pub base_commit: molten_vcs_core::ContentDigest,
    pub base_tree: molten_vcs_core::ContentDigest,
    pub agent_id: String,
    pub fence_token: u64,
    pub acquired_tick: u64,
    pub expires_at_tick: u64,
}

/// Receipt emitted by [`super::flush_workspace`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct FlushWorkspaceReceiptV1 {
    pub schema: String,
    pub workspace_id: String,
    pub repo: String,
    pub agent_id: String,
    pub fence_token: u64,
    pub base_commit: molten_vcs_core::ContentDigest,
    pub new_commit: molten_vcs_core::ContentDigest,
    pub new_tree: molten_vcs_core::ContentDigest,
    pub upserts_count: usize,
    pub deletes_count: usize,
}

/// Parameters for [`super::flush_workspace`].
#[derive(Clone, Copy, Debug)]
pub struct FlushWorkspaceRequest<'a> {
    pub workspace_id: &'a str,
    pub workspace_dir: &'a std::path::Path,
    pub commit_msg: &'a str,
    pub now_tick: u64,
}

/// Receipt emitted by [`super::reap_workspaces`].
#[derive(Clone)]
#[derive(Debug)]
#[derive(Eq)]
#[derive(PartialEq)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
pub struct ReapWorkspacesReceiptV1 {
    pub schema: String,
    pub now_tick: u64,
    pub expired_workspace_ids: Vec<String>,
}

/// Parameters for materializing a lease-fenced copy-on-write agent directory.
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
pub struct LeaseProvisionRequest<'a> {
    pub repo_name: &'a str,
    pub ref_name: &'a str,
    pub agent_id: &'a str,
    pub now_tick: u64,
    pub lease_ttl_ticks: u64,
    pub dir: &'a std::path::Path,
}
