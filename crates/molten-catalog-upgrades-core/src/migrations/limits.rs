//! Task kinds and count bounds every upgrade record and decision shares.

/// Every upgrade task kind a plan may carry.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub const SUPPORTED_TASK_KINDS: &[&str] = &[
    "install-artifact",
    "replace-artifact",
    "move-name",
    "compatibility-alias",
    "deprecate",
    "migrate-schema",
    "migrate-storage",
    "install-protocol-bridge",
    "drain-sessions",
    "update-policy",
    "update-handler-profile",
    "update-handler-policy",
    "transcript-rerun",
    "update-docs",
    "cutover",
    "rollback-pointer",
    "cleanup",
];

pub const MAX_UPGRADE_REFS: u64 = 4096;
pub const MAX_UPGRADE_DIAGNOSTICS: u64 = 4096;
pub const MAX_UPGRADE_TASKS: u64 = 1024;
pub const MAX_UPGRADE_POINTERS: u64 = 100_000;
pub const MAX_UPGRADE_SOURCE_GATES: u64 = 128;

const _: () = assert!(MAX_UPGRADE_REFS <= 100_000);
const _: () = assert!(MAX_UPGRADE_DIAGNOSTICS <= 100_000);
const _: () = assert!(MAX_UPGRADE_TASKS <= 10_000);
const _: () = assert!(MAX_UPGRADE_POINTERS <= 1_000_000);
const _: () = assert!(MAX_UPGRADE_SOURCE_GATES <= 1_000);
