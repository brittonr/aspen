pub const MAX_WORLD_BRANCH_ID_BYTES: usize = 128;
pub const MAX_WORLD_HEAD_SIGNERS: usize = 16;
pub const MAX_WORLD_HEAD_CONFLICTS: u32 = 16;
pub const MAX_WORLD_HEAD_HISTORY_NODES: usize = 4_096;
pub const MAX_WORLD_HEAD_PARENTS: usize = 64;
pub const MAX_WORLD_HEAD_LABEL_BYTES: usize = 128;
pub const MAX_WORLD_HEAD_METADATA_ENTRIES: usize = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipBounds {
    pub max_history_nodes: usize,
    pub max_parents_per_commit: usize,
    pub max_signers: usize,
    pub max_conflicts: u32,
}

impl TipBounds {
    pub const fn standard() -> Self {
        Self {
            max_history_nodes: MAX_WORLD_HEAD_HISTORY_NODES,
            max_parents_per_commit: MAX_WORLD_HEAD_PARENTS,
            max_signers: MAX_WORLD_HEAD_SIGNERS,
            max_conflicts: MAX_WORLD_HEAD_CONFLICTS,
        }
    }
}
