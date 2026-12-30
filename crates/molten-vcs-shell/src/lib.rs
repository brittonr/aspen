#![forbid(unsafe_code)]
//! Imperative shell for Aspen-backed VCS storage: persistent BLAKE3 CAS + Redb index,
//! bidirectional Git / Radicle COB mirror, Jujutsu shared op-log sync, copy-on-write agent
//! workspaces, and standalone `aspen-vcs` CLI.

pub mod cli;
pub mod git_bridge;
pub mod jj_bridge;
pub mod store;
pub mod workspace;

pub use git_bridge::ExportTreeReceiptV1;
pub use git_bridge::FleetMigrationReceiptV1;
pub use git_bridge::MigrationReceiptV1;
pub use git_bridge::export_commit_tree;
pub use git_bridge::export_git_ref;
pub use git_bridge::import_git_repo;
pub use git_bridge::import_git_repo_with_proof;
pub use git_bridge::migrate_fleet;
pub use git_bridge::parse_radicle_cob_ref;
pub use jj_bridge::JjSyncReceiptV1;
pub use jj_bridge::materialize_jj_op;
pub use jj_bridge::sync_jj_repo;
pub use store::AspenVcsStore;
pub use store::MAX_BLOB_BYTES;
pub use store::MAX_TRAVERSAL_DEPTH;
pub use store::VcsStoreError;
pub use store::VcsStoreStatus;
pub use store::read_regular_file_bounded;
pub use workspace::FlushWorkspaceReceiptV1;
pub use workspace::LeaseProvisionRequest;
pub use workspace::MAX_WORKSPACE_MANIFEST_BYTES;
pub use workspace::ReapWorkspacesReceiptV1;
pub use workspace::WORKSPACE_MANIFEST_FILENAME;
pub use workspace::WorkspaceManifest;
pub use workspace::create_workspace;
pub use workspace::create_workspace_with_id;
pub use workspace::flush_workspace;
pub use workspace::reap_workspaces;
