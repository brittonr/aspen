#![feature(register_tool)]
#![register_tool(octet)]
#![no_std]
#![forbid(unsafe_code)]
//! Pure `#![no_std]` functional core for Aspen's content-addressed VCS storage, proof-carrying
//! Multi-Raft reference authority, Jujutsu operation DAG, Radicle COB store, and copy-on-write
//! virtual agent workspace registry.

extern crate alloc;

mod engine;
mod objects;

pub mod model {
    pub use crate::objects::*;
}
pub mod state_machine {
    pub use crate::engine::*;
}

#[cfg(test)]
mod tests;

pub use engine::ApplyOutcome;
pub use engine::ApplyReceipt;
pub use engine::CobRecord;
pub use engine::JjOpLogState;
pub use engine::JjOperation;
pub use engine::MAX_ANCESTRY_WALK_STEPS;
pub use engine::MAX_COB_PAYLOAD_BYTES;
pub use engine::MissingObjectsDelta;
pub use engine::OverlayDelta;
pub use engine::ProofCarryingMergeBundle;
pub use engine::ProtectedBranchPolicy;
pub use engine::RefRecord;
pub use engine::RepositoryCommand;
pub use engine::RepositoryStateMachine;
pub use engine::StateError;
pub use engine::VCS_SNAPSHOT_SCHEMA_VERSION;
pub use engine::VirtualWorkspaceLease;
pub use objects::BlobContent;
pub use objects::CommitRecord;
pub use objects::ContentDigest;
pub use objects::FileMode;
pub use objects::MAX_AUTHOR_BYTES;
pub use objects::MAX_IDENTIFIER_BYTES;
pub use objects::MAX_MESSAGE_BYTES;
pub use objects::MAX_PATH_BYTES;
pub use objects::MAX_TREE_ENTRIES;
pub use objects::ModelError;
pub use objects::RevisionDigestInput;
pub use objects::RevisionDraft;
pub use objects::TreeEntry;
pub use objects::TreeSnapshot;
pub use objects::VCS_COMMIT_DOMAIN;
pub use objects::VCS_SNAPSHOT_PRESERVES_LABEL;
pub use objects::VCS_STATE_DOMAIN;
pub use objects::VCS_TREE_DOMAIN;
pub use objects::compute_commit_digest;
pub use objects::compute_tree_digest;
pub use objects::validate_git_oid;
pub use objects::validate_identifier;
pub use objects::validate_ref_name;
pub use objects::validate_relative_path;
pub use objects::validate_repo_name;
