pub const WORLD_DIFF_SCHEMA: &str = "molten.world-diff.v1";
pub const WORLD_MERGE_PLAN_SCHEMA: &str = "molten.world-merge-plan.v3";
pub const WORLD_MERGE_CONFLICT_SCHEMA: &str = "molten.world-merge-conflict.v1";
pub const WORLD_MERGE_RESULT_SCHEMA: &str = "molten.world-merge-result.v1";
pub const MAX_WORLD_MERGE_ROOTS: u32 = 32;
pub const MAX_WORLD_MERGE_KEYS: u32 = 4_096;
pub const MAX_WORLD_MERGE_VALUE_BYTES: u64 = 1_048_576;
pub const MAX_WORLD_MERGE_CONFLICTS: u32 = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinBounds {
    pub max_roots: u32,
    pub max_keys: u32,
    pub max_value_bytes: u64,
    pub max_conflicts: u32,
}

impl JoinBounds {
    pub const fn standard() -> Self {
        Self {
            max_roots: MAX_WORLD_MERGE_ROOTS,
            max_keys: MAX_WORLD_MERGE_KEYS,
            max_value_bytes: MAX_WORLD_MERGE_VALUE_BYTES,
            max_conflicts: MAX_WORLD_MERGE_CONFLICTS,
        }
    }
}
