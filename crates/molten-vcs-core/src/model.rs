//! Content-addressed VCS data model (`VcsDigest`, `VcsBlob`, `VcsTreeEntry`, `VcsTree`,
//! `VcsCommit`) with canonical BLAKE3 identity and strict path/identifier validation.

mod commit;
mod digest;
mod tree;
mod validate;

pub use commit::VcsCommit;
pub use commit::VcsRevisionDigestInput;
pub use commit::VcsRevisionDraft;
pub use commit::compute_commit_digest;
pub use digest::VcsDigest;
pub use digest::VcsModelError;
pub use tree::VcsBlob;
pub use tree::VcsFileMode;
pub use tree::VcsTree;
pub use tree::VcsTreeEntry;
pub use tree::compute_tree_digest;
pub use validate::validate_git_oid;
pub use validate::validate_identifier;
pub use validate::validate_ref_name;
pub use validate::validate_relative_path;
pub use validate::validate_repo_name;

/// Domain tag for canonical VCS Merkle tree digests.
pub const VCS_TREE_DOMAIN: &[u8] = b"aspen.vcs.tree.v1\0";
/// Domain tag for canonical VCS commit digests.
pub const VCS_COMMIT_DOMAIN: &[u8] = b"aspen.vcs.commit.v1\0";
/// Domain tag for canonical VCS state machine root digests.
pub const VCS_STATE_DOMAIN: &[u8] = b"aspen.vcs.state.v1\0";
/// Preserves record label for canonical state machine snapshots.
pub const VCS_SNAPSHOT_PRESERVES_LABEL: &str = "aspen.vcs.snapshot.v1";

/// Maximum length in bytes of a validated VCS relative path.
pub const MAX_PATH_BYTES: usize = 4_096;
/// Maximum length in bytes of a validated identifier (repo, ref, agent, actor, cob type/id).
pub const MAX_IDENTIFIER_BYTES: usize = 256;
/// Maximum length in bytes of a commit author field.
pub const MAX_AUTHOR_BYTES: usize = 512;
/// Maximum length in bytes of a commit message.
pub const MAX_MESSAGE_BYTES: usize = 65_536;
/// Maximum number of entries allowed in a single tree object.
pub const MAX_TREE_ENTRIES: usize = 1_000_000;
