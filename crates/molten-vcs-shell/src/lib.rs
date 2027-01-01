#![feature(register_tool)]
#![register_tool(octet)]
#![forbid(unsafe_code)]
//! Imperative shell for Aspen-backed VCS storage: persistent BLAKE3 CAS + Redb index,
//! bidirectional Git / Radicle COB mirror, Jujutsu shared op-log sync, copy-on-write agent
//! workspaces, and standalone `aspen-vcs` CLI.

mod checkout;
pub mod cli;
mod mirror;
mod oplog;
mod vault;

pub mod git_bridge {
    pub use crate::mirror::*;
}
pub mod jj_bridge {
    pub use crate::oplog::*;
}
pub mod store {
    pub use crate::vault::*;
}
pub mod workspace {
    pub use crate::checkout::*;
}

pub use checkout::FlushWorkspaceReceiptV1;
pub use checkout::LeaseProvisionRequest;
pub use checkout::MAX_WORKSPACE_MANIFEST_BYTES;
pub use checkout::ReapWorkspacesReceiptV1;
pub use checkout::WORKSPACE_MANIFEST_FILENAME;
pub use checkout::WorkspaceManifest;
pub use checkout::create_workspace;
pub use checkout::create_workspace_with_id;
pub use checkout::flush_workspace;
pub use checkout::reap_workspaces;
pub use mirror::ExportTreeReceiptV1;
pub use mirror::FleetMigrationReceiptV1;
pub use mirror::MigrationReceiptV1;
pub use mirror::export_commit_tree;
pub use mirror::export_git_ref;
pub use mirror::import_git_repo;
pub use mirror::import_git_repo_with_proof;
pub use mirror::migrate_fleet;
pub use mirror::parse_radicle_cob_ref;
pub use oplog::JjSyncReceiptV1;
pub use oplog::materialize_jj_op;
pub use oplog::sync_jj_repo;
pub use vault::AspenRepositoryStore;
pub use vault::MAX_BLOB_BYTES;
pub use vault::MAX_TRAVERSAL_DEPTH;
pub use vault::RepositoryStoreError;
pub use vault::RepositoryStoreStatus;
pub use vault::read_regular_file_bounded;
