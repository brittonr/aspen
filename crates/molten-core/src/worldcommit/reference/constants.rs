pub const WORLD_COMMIT_SCHEMA: &str = "molten.world-commit.v1";
pub const WORLD_COMMIT_CAPTURE_RECEIPT_SCHEMA: &str = "molten.world-commit.capture-receipt.v1";
pub const WORLD_COMMIT_CLOSURE_REPORT_SCHEMA: &str = "molten.world-commit.closure-report.v1";
pub const WORLD_COMMIT_RESTORE_PLAN_SCHEMA: &str = "molten.world-commit.restore-plan.v1";
pub const WORLD_COMMIT_DETACHED_EVIDENCE_SCHEMA: &str = "molten.world-commit.detached-evidence.v1";
pub const WORLD_COMMIT_ARTIFACT_AUTH_PROFILE: &str = "molten-world-commit-v1";

pub const MAX_WORLD_COMMIT_PARENTS: usize = 32;
pub const MAX_WORLD_COMMIT_ROOTS: usize = 16;
pub const MAX_WORLD_COMMIT_REVISION_FENCES: usize = 16;
pub const MAX_WORLD_COMMIT_CLOSURE_OBJECTS: usize = 4_096;
pub const MAX_WORLD_COMMIT_CANONICAL_BYTES: usize = 1_048_576;
pub const MAX_WORLD_COMMIT_SOURCE_ID_BYTES: usize = 256;
