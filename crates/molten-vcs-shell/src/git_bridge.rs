//! Safe bidirectional Git and Radicle COB mirror bridge for Aspen VCS storage.
//!
//! Invokes `git` directly via `std::process::Command` with zero shell interpolation, bounded
//! stdout/stderr reads, validated Git OIDs, and strict BLAKE3 integrity verification on both
//! import and tree export.

mod cob;
mod commit;
mod export;
mod import;
mod process;
mod receipts;

pub use self::cob::parse_radicle_cob_ref;
pub use self::export::export_commit_tree;
pub use self::export::export_git_ref;
pub use self::import::import_git_repo;
pub use self::import::import_git_repo_with_proof;
pub use self::import::migrate_fleet;
pub use self::process::run_git;
pub use self::receipts::ExportTreeReceiptV1;
pub use self::receipts::FleetMigrationReceiptV1;
pub use self::receipts::MigrationReceiptV1;
