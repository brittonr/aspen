#![no_std]
#![forbid(unsafe_code)]
//! Pure `#![no_std]` functional core for Aspen's content-addressed VCS storage, proof-carrying
//! Multi-Raft reference authority, Jujutsu operation DAG, Radicle COB store, and copy-on-write
//! virtual agent workspace registry.

extern crate alloc;

pub mod model;
pub mod state_machine;

#[cfg(test)]
mod tests;

pub use model::MAX_AUTHOR_BYTES;
pub use model::MAX_IDENTIFIER_BYTES;
pub use model::MAX_MESSAGE_BYTES;
pub use model::MAX_PATH_BYTES;
pub use model::MAX_TREE_ENTRIES;
pub use model::VCS_COMMIT_DOMAIN;
pub use model::VCS_SNAPSHOT_PRESERVES_LABEL;
pub use model::VCS_STATE_DOMAIN;
pub use model::VCS_TREE_DOMAIN;
pub use model::VcsBlob;
pub use model::VcsCommit;
pub use model::VcsDigest;
pub use model::VcsFileMode;
pub use model::VcsModelError;
pub use model::VcsRevisionDigestInput;
pub use model::VcsRevisionDraft;
pub use model::VcsTree;
pub use model::VcsTreeEntry;
pub use model::compute_commit_digest;
pub use model::compute_tree_digest;
pub use model::validate_git_oid;
pub use model::validate_identifier;
pub use model::validate_ref_name;
pub use model::validate_relative_path;
pub use model::validate_repo_name;
pub use state_machine::CobRecord;
pub use state_machine::JjOpLogState;
pub use state_machine::JjOperation;
pub use state_machine::MAX_ANCESTRY_WALK_STEPS;
pub use state_machine::MAX_COB_PAYLOAD_BYTES;
pub use state_machine::MissingObjectsDelta;
pub use state_machine::OverlayDelta;
pub use state_machine::ProofCarryingMergeBundle;
pub use state_machine::ProtectedBranchPolicy;
pub use state_machine::RefRecord;
pub use state_machine::VCS_SNAPSHOT_SCHEMA_VERSION;
pub use state_machine::VcsApplyOutcome;
pub use state_machine::VcsApplyReceipt;
pub use state_machine::VcsCommand;
pub use state_machine::VcsStateError;
pub use state_machine::VcsStateMachine;
pub use state_machine::VirtualWorkspaceLease;
