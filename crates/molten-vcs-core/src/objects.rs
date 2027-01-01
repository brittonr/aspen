//! Content-addressed VCS data model (`ContentDigest`, `BlobContent`, `TreeEntry`, `TreeSnapshot`,
//! `CommitRecord`) with canonical BLAKE3 identity and strict path/identifier validation.

mod changeset;
mod checksum;
mod dir;
mod rules;

pub use changeset::CommitRecord;
pub use changeset::RevisionDigestInput;
pub use changeset::RevisionDraft;
pub use changeset::compute_commit_digest;
pub use checksum::ContentDigest;
pub use checksum::ModelError;
pub use dir::BlobContent;
pub use dir::FileMode;
pub use dir::TreeEntry;
pub use dir::TreeSnapshot;
pub use dir::compute_tree_digest;
pub use rules::validate_git_oid;
pub use rules::validate_identifier;
pub use rules::validate_ref_name;
pub use rules::validate_relative_path;
pub use rules::validate_repo_name;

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
